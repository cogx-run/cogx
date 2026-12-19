//! WebSocket 统一二进制帧格式：`[版本 u8][类型 u8][头长度 u32 大端][UTF-8 JSON 头][原始载荷]`。
//!
//! 本模块只做纯字节布局解析与编码，不依赖 WebSocket、HTTP 或 Tauri。

use crate::error::CogxError;

/// 当前帧版本号；后续扩展协议时递增，旧版本直接拒绝。
pub const FRAME_VERSION: u8 = 1;
/// 固定前缀长度：版本 1 字节 + 类型 1 字节 + 头长度 4 字节。
pub const FRAME_PREFIX_LEN: usize = 6;
/// JSON 头最大长度：覆盖 1 MB events.emit 数据与参数信封，防止畸形帧占用异常内存。
pub const FRAME_HEADER_MAX_BYTES: usize = 2 * 1024 * 1024;
/// 单条 WS 消息上限：32 MB 文件/出网响应载荷 + 2 MB 头。
pub const FRAME_MESSAGE_MAX_BYTES: usize = 34 * 1024 * 1024;

/// 消息类型：请求、响应、推送。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameKind {
    Request = 1,
    Response = 2,
    Push = 3,
}

impl FrameKind {
    /// 把前缀里的类型字节还原成枚举；未知取值直接报参数错误。
    pub fn from_byte(value: u8) -> anyhow::Result<Self> {
        match value {
            1 => Ok(Self::Request),
            2 => Ok(Self::Response),
            3 => Ok(Self::Push),
            other => {
                Err(CogxError::invalid_argument(format!("unknown frame kind: {other}")).into())
            }
        }
    }

    pub fn as_byte(self) -> u8 {
        self as u8
    }
}

/// 解析后的帧布局；头与载荷用区间表示，避免业务层显式生命周期标注与多余拷贝。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameLayout {
    /// 帧类型。
    pub kind: FrameKind,
    /// JSON 头在原始字节中的起始偏移。
    pub header_start: usize,
    /// JSON 头结束偏移（不含）。
    pub header_end: usize,
    /// 原始载荷起始偏移，等于 `header_end`。
    pub payload_start: usize,
}

/// 校验帧前缀并返回各段区间；载荷延伸到输入字节末尾。
///
/// 思路：依次检查长度上限、版本、类型与头长度，全部通过后计算偏移区间。
pub fn parse_frame_layout(bytes: &[u8]) -> anyhow::Result<FrameLayout> {
    if bytes.len() < FRAME_PREFIX_LEN {
        return Err(CogxError::invalid_argument("frame is shorter than prefix").into());
    }
    if bytes.len() > FRAME_MESSAGE_MAX_BYTES {
        return Err(CogxError::too_large("frame exceeds maximum message size").into());
    }
    if bytes[0] != FRAME_VERSION {
        return Err(CogxError::invalid_argument(format!(
            "unsupported frame version: {}",
            bytes[0]
        ))
        .into());
    }
    let kind = FrameKind::from_byte(bytes[1])?;
    let header_len = u32::from_be_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
    if header_len > FRAME_HEADER_MAX_BYTES {
        return Err(CogxError::invalid_argument(format!(
            "frame header exceeds {FRAME_HEADER_MAX_BYTES} bytes"
        ))
        .into());
    }
    let header_end = FRAME_PREFIX_LEN
        .checked_add(header_len)
        .ok_or_else(|| CogxError::invalid_argument("frame header length overflow"))?;
    if header_end > bytes.len() {
        return Err(CogxError::invalid_argument("frame header is truncated").into());
    }
    Ok(FrameLayout {
        kind,
        header_start: FRAME_PREFIX_LEN,
        header_end,
        payload_start: header_end,
    })
}

/// 组装完整二进制帧；头必须是合法 UTF-8，载荷原样附带。
pub fn encode_frame(kind: FrameKind, header_json: &str, payload: &[u8]) -> anyhow::Result<Vec<u8>> {
    let header_bytes = header_json.as_bytes();
    if header_bytes.len() > FRAME_HEADER_MAX_BYTES {
        return Err(CogxError::too_large("frame header exceeds maximum size").into());
    }
    let total = FRAME_PREFIX_LEN + header_bytes.len() + payload.len();
    if total > FRAME_MESSAGE_MAX_BYTES {
        return Err(CogxError::too_large("frame exceeds maximum message size").into());
    }
    let header_len = u32::try_from(header_bytes.len())
        .map_err(|_| CogxError::too_large("frame header exceeds maximum size"))?;
    let mut output = Vec::with_capacity(total);
    output.push(FRAME_VERSION);
    output.push(kind.as_byte());
    output.extend_from_slice(&header_len.to_be_bytes());
    output.extend_from_slice(header_bytes);
    output.extend_from_slice(payload);
    Ok(output)
}

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::FRAME_HEADER_MAX_BYTES;
    use super::FrameKind;
    use super::encode_frame;
    use super::parse_frame_layout;
    use crate::contract::ErrorCode;
    use crate::error::CogxError;

    // 覆盖：带二进制载荷的帧编码后能原样解析出类型、头与载荷。
    #[test]
    fn round_trips_header_and_binary_payload() -> anyhow::Result<()> {
        let payload = [0u8, 1, 2, 255, 128, 0];
        let frame = encode_frame(FrameKind::Request, "{\"id\":1}", &payload)?;
        let layout = parse_frame_layout(&frame)?;
        assert_eq!(layout.kind, FrameKind::Request);
        assert_eq!(
            &frame[layout.header_start..layout.header_end],
            b"{\"id\":1}"
        );
        assert_eq!(&frame[layout.payload_start..], &payload);
        Ok(())
    }

    // 覆盖：固定字节样例与前端黄金测试一致，防止跨端协议漂移。
    #[test]
    fn golden_frame_bytes_stay_stable_for_cross_language_clients() -> anyhow::Result<()> {
        let frame = encode_frame(FrameKind::Response, "{\"id\":1}", &[0, 255])?;
        assert_eq!(
            frame,
            vec![
                1, 2, 0, 0, 0, 8, b'{', b'"', b'i', b'd', b'"', b':', b'1', b'}', 0, 255
            ]
        );
        let layout = parse_frame_layout(&frame)?;
        assert_eq!(layout.header_start, 6);
        assert_eq!(layout.header_end, 14);
        assert_eq!(layout.payload_start, 14);
        Ok(())
    }

    // 覆盖：无载荷帧的载荷区间为空，头结束位置等于帧长度。
    #[test]
    fn round_trips_json_only_frame_without_payload() -> anyhow::Result<()> {
        let frame = encode_frame(FrameKind::Response, "{\"id\":2,\"ok\":true}", &[])?;
        let layout = parse_frame_layout(&frame)?;
        assert_eq!(layout.kind, FrameKind::Response);
        assert_eq!(layout.header_end, frame.len());
        assert_eq!(layout.payload_start, frame.len());
        Ok(())
    }

    // 覆盖：版本号、类型字节错误以及前缀/头被截断时一律拒绝。
    #[test]
    fn rejects_bad_version_kind_and_truncated_frames() -> anyhow::Result<()> {
        let mut frame = encode_frame(FrameKind::Push, "{}", &[])?;
        frame[0] = 9;
        assert!(parse_frame_layout(&frame).is_err());

        let mut frame = encode_frame(FrameKind::Push, "{}", &[])?;
        frame[1] = 9;
        assert!(parse_frame_layout(&frame).is_err());

        let frame = encode_frame(FrameKind::Push, "{}", &[])?;
        assert!(parse_frame_layout(&frame[..5]).is_err());
        assert!(parse_frame_layout(&frame[..7]).is_err());
        Ok(())
    }

    // 覆盖：声明头长度超过上限时返回 INVALID_ARGUMENT。
    #[test]
    fn rejects_oversized_header_and_reports_too_large() -> anyhow::Result<()> {
        let mut frame = encode_frame(FrameKind::Response, "{}", &[])?;
        let oversized = (FRAME_HEADER_MAX_BYTES as u32 + 1).to_be_bytes();
        frame[2..6].copy_from_slice(&oversized);
        let error = parse_frame_layout(&frame).expect_err("oversized header");
        let cogx = match error.downcast::<CogxError>() {
            Ok(value) => value,
            Err(_) => return Err(anyhow::anyhow!("expected CogxError")),
        };
        assert_eq!(cogx.code, ErrorCode::InvalidArgument);
        Ok(())
    }
}
