//! 来源标识规范（冻结）：URL 规范化 `url-v1`、128 位 SHA-256 来源 ID 与挂载源清单标识。
//!
//! 身份 ID 用于所有存储、日志、授权与协议字段，任何机器对同一来源必须算出相同结果；
//! 地址规范化规则一旦启用不得修改，未来需要调整只能启用新前缀（如 `net2-`）。

use sha2::Digest;
use sha2::Sha256;
use url::Host;
use url::Url;

use crate::contract::SourceId;
use crate::error::CogxError;

/// 挂载源目录内清单文件名；随目录携带稳定来源标识。
pub const MOUNT_MANIFEST_FILE: &str = ".cogx-source.json";

/// 来源 ID 哈希前缀：网络源。
pub const NET_SOURCE_PREFIX: &str = "net-";
/// 来源 ID 哈希前缀：挂载源（无清单时的路径哈希兜底）。
pub const MOUNT_SOURCE_PREFIX: &str = "mount-";
/// 来源 ID 哈希前缀：GitHub 源。
pub const GITHUB_SOURCE_PREFIX: &str = "github-";

/// 取 SHA-256 前 16 字节（128 位）转 32 位小写十六进制。
pub fn sha256_hex_32(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(32);
    for byte in digest.iter().take(16) {
        output.push_str(&format!("{byte:02x}"));
    }
    output
}

/// 生成随机 128 位十六进制标识；用于挂载源清单首次登记。
pub fn random_hex_32() -> anyhow::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| {
        CogxError::internal(format!("failed to generate source id randomness: {error}"))
    })?;
    let mut output = String::with_capacity(32);
    for byte in bytes {
        output.push_str(&format!("{byte:02x}"));
    }
    Ok(output)
}

// 归一化百分号编码：未保留字符解码为字面量，其余百分号十六进制转大写。
fn normalize_percent_encoding(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut output = String::with_capacity(input.len());
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '%'
            && index + 2 < chars.len()
            && chars[index + 1].is_ascii_hexdigit()
            && chars[index + 2].is_ascii_hexdigit()
        {
            let high = chars[index + 1];
            let low = chars[index + 2];
            let byte =
                ((high.to_digit(16).unwrap_or(0) as u8) << 4) | low.to_digit(16).unwrap_or(0) as u8;
            let decoded = byte as char;
            let unreserved =
                byte.is_ascii_alphanumeric() || matches!(decoded, '-' | '.' | '_' | '~');
            if unreserved {
                output.push(decoded);
            } else {
                output.push('%');
                output.push(high.to_ascii_uppercase());
                output.push(low.to_ascii_uppercase());
            }
            index += 3;
            continue;
        }
        output.push(ch);
        index += 1;
    }
    output
}

// 归一化主机：域名小写并去末尾点，IPv4 / IPv6 使用标准写法。
fn normalize_host(host: Host<&str>) -> anyhow::Result<String> {
    match host {
        Host::Domain(domain) => {
            let normalized = domain.trim_end_matches('.').to_ascii_lowercase();
            if normalized.is_empty() {
                return Err(
                    CogxError::invalid_argument("source url host must not be empty").into(),
                );
            }
            Ok(normalized)
        }
        Host::Ipv4(address) => Ok(address.to_string()),
        Host::Ipv6(address) => Ok(format!("[{address}]")),
    }
}

/// 冻结的 `url-v1` 地址规范化：仅本地字符串规则，不联网、不跟随重定向。
///
/// 规则：去首尾空白并拒绝内部空白/控制字符；仅 http/https；拒绝用户信息；
/// 主机小写、去末尾点；去默认端口；路径消解点段、保留大小写、去末尾斜杠；
/// 查询串保留并归一化百分号编码；丢弃 fragment。
pub fn normalize_source_url(raw: &str) -> anyhow::Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CogxError::invalid_argument("source url must not be empty").into());
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(CogxError::invalid_argument(
            "source url must not contain whitespace or control characters",
        )
        .into());
    }
    let parsed = Url::parse(trimmed)
        .map_err(|error| CogxError::invalid_argument(format!("invalid source url: {error}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CogxError::invalid_argument("source url must use http or https").into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CogxError::invalid_argument("source url must not contain credentials").into());
    }
    let host = parsed
        .host()
        .ok_or_else(|| CogxError::invalid_argument("source url host is missing"))?;
    let host = normalize_host(host)?;
    let mut canonical = format!("{}://{}", parsed.scheme(), host);
    if let Some(port) = parsed.port() {
        canonical.push(':');
        canonical.push_str(&port.to_string());
    }
    let mut path = normalize_percent_encoding(parsed.path());
    while path.len() > 1 && path.ends_with('/') {
        path.pop();
    }
    if path.is_empty() {
        path.push('/');
    }
    canonical.push_str(&path);
    if let Some(query) = parsed.query() {
        canonical.push('?');
        canonical.push_str(&normalize_percent_encoding(query));
    }
    Ok(canonical)
}

/// 由网络源描述文件地址计算来源标识：`net-` + 身份输入串的 128 位 SHA-256 十六进制。
///
/// 身份输入串为 `host[:port]/path[?query]`，协议不参与：同一地址换 http/https 仍是同一来源。
pub fn net_source_id_for_url(raw_url: &str) -> anyhow::Result<SourceId> {
    let canonical = normalize_source_url(raw_url)?;
    let identity_input = strip_url_scheme(&canonical);
    let hash = sha256_hex_32(identity_input.as_bytes());
    SourceId::parse(&format!("{NET_SOURCE_PREFIX}{hash}"))
}

// 从 url-v1 规范化地址去掉协议前缀，得到冻结的 net- 身份输入串。
fn strip_url_scheme(canonical: &str) -> &str {
    match canonical.split_once("://") {
        Some((_, rest)) => rest,
        None => canonical,
    }
}

/// 由规范化路径文本计算挂载源兜底标识：`mount-` + 路径的 128 位 SHA-256 十六进制。
pub fn mount_source_id_for_path_text(path_text: &str) -> anyhow::Result<SourceId> {
    let normalized = crate::file::normalize_path_key(path_text).replace('\\', "/");
    let hash = sha256_hex_32(normalized.as_bytes());
    SourceId::parse(&format!("{MOUNT_SOURCE_PREFIX}{hash}"))
}

/// 构造清单中的挂载源标识：`mount-` + 32 位小写十六进制。
pub fn mount_source_id_from_hex(hex: &str) -> anyhow::Result<SourceId> {
    let trimmed = hex.trim().to_ascii_lowercase();
    SourceId::parse(&format!("{MOUNT_SOURCE_PREFIX}{trimmed}"))
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    // 覆盖：url-v1 规范化固定向量（大小写主机、默认端口、点段、末尾斜杠、查询与 fragment）。
    #[test]
    fn normalizes_source_url_with_frozen_rules() -> anyhow::Result<()> {
        assert_eq!(
            normalize_source_url("  HTTPS://Example.COM:443/a/./b/../source.json/  ")?,
            "https://example.com/a/source.json"
        );
        assert_eq!(
            normalize_source_url("http://Example.com:80/")?,
            "http://example.com/"
        );
        assert_eq!(
            normalize_source_url("https://example.com/源/source.json?tag=%e4%b8%ad")?,
            "https://example.com/%E6%BA%90/source.json?tag=%E4%B8%AD"
        );
        assert_eq!(
            normalize_source_url("https://example.com/source.json?b=2&a=1#section")?,
            "https://example.com/source.json?b=2&a=1"
        );
        assert_eq!(
            normalize_source_url("https://example.com:8443//x//source.json")?,
            "https://example.com:8443//x//source.json"
        );
        Ok(())
    }

    // 覆盖：拒绝非 http(s)、含凭据、含内部空白与空地址。
    #[test]
    fn rejects_invalid_source_urls() {
        assert!(normalize_source_url("").is_err());
        assert!(normalize_source_url("ftp://example.com/source.json").is_err());
        assert!(normalize_source_url("https://user:pass@example.com/source.json").is_err());
        assert!(normalize_source_url("https://example.com/a b/source.json").is_err());
    }

    // 覆盖：同一来源的等价地址得到相同 net 标识，128 位十六进制且稳定；协议不参与身份。
    #[test]
    fn derives_deterministic_net_source_id() -> anyhow::Result<()> {
        let first = net_source_id_for_url("HTTPS://Example.com:443/repo/source.json/")?;
        let second = net_source_id_for_url("https://example.com/repo/source.json")?;
        assert_eq!(first, second);
        assert!(first.as_str().starts_with("net-"));
        assert_eq!(first.as_str().len(), SourceId::NET_LEN);
        let plaintext = net_source_id_for_url("http://example.com/repo/source.json")?;
        assert_eq!(first, plaintext);
        let other = net_source_id_for_url("https://example.com/other/source.json")?;
        assert_ne!(first, other);
        let sha = sha256_hex_32(b"example.com/repo/source.json");
        assert_eq!(first.as_str(), format!("net-{sha}"));
        Ok(())
    }

    // 覆盖：挂载源兜底路径哈希稳定且为 32 位十六进制，清单十六进制解析校验格式。
    #[test]
    fn derives_mount_source_ids() -> anyhow::Result<()> {
        let id = mount_source_id_for_path_text("/tmp/My-Mount/")?;
        assert_eq!(id, mount_source_id_for_path_text("/tmp/My-Mount/")?);
        assert_eq!(id.as_str().len(), SourceId::MOUNT_LEN);
        assert!(id.is_mount());
        let manifest = mount_source_id_from_hex("0123456789ABCDEF0123456789abcdef")?;
        assert_eq!(manifest.as_str(), "mount-0123456789abcdef0123456789abcdef");
        assert!(mount_source_id_from_hex("not-hex").is_err());
        assert_eq!(random_hex_32()?.len(), 32);
        Ok(())
    }
}
