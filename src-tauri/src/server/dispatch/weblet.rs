//! Weblet 内部文件读取：经 IPC 分块代读插件目录内的原始文件，供相对路径 `cogx.fetch` 使用。

use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::path::PathBuf;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::file::resolve_api_path;
use cogx_core::injection::media_type_for_path;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::DispatchOutput;
use crate::state::ServerState;

/// 单块读取上限：控制在二进制帧消息上限内，大文件由前端循环取完。
const WEBLET_LOCAL_CHUNK_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct LocalFetchParams {
    path: String,
    #[serde(default)]
    offset: u64,
}

/// `internal.weblet_local_fetch`：按偏移读取插件文件分块；文件不存在返回 404 状态而非错误。
///
/// 思路：按插件域查代码目录，规范化相对路径并限制在目录内，再按 8 MB 分块读取。
pub(super) async fn handle_weblet_local_fetch(
    state: &ServerState,
    domain: &str,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let parsed: LocalFetchParams = serde_json::from_value(params).map_err(|error| {
        CogxError::new(
            ErrorCode::InvalidArgument,
            format!("invalid weblet_local_fetch params: {error}"),
        )
    })?;
    let lookup_domain = domain.to_string();
    let directory = state
        .core
        .call(move |core| {
            core.plugin_asset(&lookup_domain)
                .map(|asset| asset.directory)
        })
        .await?;
    let Some(directory) = directory else {
        return Ok(not_found_output());
    };
    let relative = normalize_weblet_fetch_path(&parsed.path);
    let resolved = match resolve_api_path(&directory, &relative) {
        Ok(value) => value,
        Err(_) => return Ok(not_found_output()),
    };
    // 文件读取走阻塞线程，避免在异步分发里同步读盘阻塞工作线程。
    let content_type = media_type_for_path(&relative);
    tokio::task::spawn_blocking(move || read_local_chunk(resolved, parsed.offset, content_type))
        .await
        .map_err(|error| CogxError::internal(format!("weblet fetch task failed: {error}")))?
}

// 从插件目录读取指定偏移的分块内容；文件不存在或不是普通文件返回 404 结构。
fn read_local_chunk(
    resolved: PathBuf,
    offset: u64,
    content_type: &'static str,
) -> anyhow::Result<DispatchOutput> {
    let metadata = match cogx_fs::metadata(&resolved) {
        Ok(value) if value.is_file() => value,
        _ => return Ok(not_found_output()),
    };
    let total = metadata.len();
    if offset >= total && total > 0 {
        return Ok(DispatchOutput {
            result: json!({
                "status": 200,
                "size": total,
                "chunk_length": 0,
                "eof": true,
                "content_type": content_type,
            }),
            payload: Some(Vec::new()),
        });
    }
    let remaining = total.saturating_sub(offset) as usize;
    let read_len = remaining.min(WEBLET_LOCAL_CHUNK_BYTES);
    let mut file = cogx_fs::open_options()
        .read(true)
        .open(&resolved)
        .map_err(|error| CogxError::internal(format!("failed to open weblet file: {error}")))?;
    file.seek(SeekFrom::Start(offset))
        .map_err(|error| CogxError::internal(format!("failed to seek weblet file: {error}")))?;
    let mut buffer = vec![0u8; read_len];
    let mut filled = 0usize;
    while filled < read_len {
        let count = file
            .read(&mut buffer[filled..])
            .map_err(|error| CogxError::internal(format!("failed to read weblet file: {error}")))?;
        if count == 0 {
            break;
        }
        filled += count;
    }
    buffer.truncate(filled);
    let next = offset.saturating_add(filled as u64);
    let eof = next >= total;
    Ok(DispatchOutput {
        result: json!({
            "status": 200,
            "size": total,
            "chunk_length": filled,
            "eof": eof,
            "content_type": content_type,
        }),
        payload: Some(buffer),
    })
}

// 规整请求路径：去掉前导斜杠，空路径或目录路径落到 index.html。
fn normalize_weblet_fetch_path(raw: &str) -> String {
    let trimmed = raw.trim_start_matches('/');
    if trimmed.is_empty() || trimmed.ends_with('/') {
        return format!("{trimmed}index.html");
    }
    trimmed.to_string()
}

// 404 响应：与一般插件本地 fetch 一致返回空载荷与 404 状态。
fn not_found_output() -> DispatchOutput {
    DispatchOutput {
        result: json!({
            "status": 404,
            "size": 0,
            "chunk_length": 0,
            "eof": true,
        }),
        payload: Some(Vec::new()),
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::normalize_weblet_fetch_path;

    // 覆盖：空路径、根路径与目录路径统一落到 index.html，其余去掉前导斜杠。
    #[test]
    fn normalizes_weblet_relative_paths() {
        assert_eq!(normalize_weblet_fetch_path(""), "index.html");
        assert_eq!(normalize_weblet_fetch_path("/"), "index.html");
        assert_eq!(normalize_weblet_fetch_path("assets/"), "assets/index.html");
        assert_eq!(
            normalize_weblet_fetch_path("/assets/app.js"),
            "assets/app.js"
        );
        assert_eq!(normalize_weblet_fetch_path("data/a.json"), "data/a.json");
    }
}
