//! 契约限额与默认值：文档《4.1.API详细设计》与《4.3.安全与权限模型》承诺的数值统一在这里声明。

/// 出网单次响应体上限：32 MB，超出返回 `TOO_LARGE`。
pub const MAX_FETCH_RESPONSE_BYTES: u64 = 32 * 1024 * 1024;
/// 出网默认超时 30 秒；调用方传 0 表示不限制。
pub const DEFAULT_FETCH_TIMEOUT_MS: u64 = 30_000;
/// 出网最多跟随的重定向次数。
pub const MAX_FETCH_REDIRECTS: usize = 10;
/// 禁止插件自行设置的请求头（浏览器标准禁止列表）。
pub const FORBIDDEN_FETCH_REQUEST_HEADERS: [&str; 4] = ["cookie", "origin", "referer", "host"];

/// 出网并发上限：单实例并发 8、单实例排队 32、全局并发 64。
pub const FETCH_PLUGIN_CONCURRENCY: usize = 8;
pub const FETCH_PLUGIN_QUEUE: usize = 32;
pub const FETCH_GLOBAL_CONCURRENCY: usize = 64;

/// 插件 `plugin_api_ready` 握手超时（秒）。
pub const READY_HANDSHAKE_TIMEOUT_SECS: u64 = 5;

/// 一般插件页面加载 Started 后等待 Finished 的超时（秒）。
pub const PAGE_LOAD_TIMEOUT_SOLO_SECS: u64 = 10;
/// Weblet 页面加载 Started 后等待 Finished 的超时（秒）。
pub const PAGE_LOAD_TIMEOUT_WEBLET_SECS: u64 = 30;

/// 一般插件页面慢启动告警阈值（秒）：`plugin_api_ready` 耗时超过该值记 warn。
pub const SLOW_START_SOLO_SECS: u64 = 10;
/// Weblet 页面慢启动告警阈值（秒）：加载远程站点，阈值放宽到 30 秒。
pub const SLOW_START_WEBLET_SECS: u64 = 30;

/// 本地路径导入一次最多传入的路径数量，避免一次请求长时间阻塞。
pub const MAX_LOCAL_IMPORT_PATHS: usize = 64;

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::DEFAULT_FETCH_TIMEOUT_MS;
    use super::FORBIDDEN_FETCH_REQUEST_HEADERS;
    use super::MAX_FETCH_RESPONSE_BYTES;

    // 覆盖：导出前端需要的契约限额常量，避免 TS 侧重复写死数值。
    #[test]
    fn export_bindings_limits() -> anyhow::Result<()> {
        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("frontend")
            .join("shared")
            .join("types");
        std::fs::create_dir_all(&directory)?;
        let mut output = String::new();
        output.push_str("// 由 Rust 契约限额常量自动生成，禁止手改。\n\n");
        output.push_str(&format!(
            "export const MAX_FETCH_RESPONSE_BYTES = {MAX_FETCH_RESPONSE_BYTES};\n"
        ));
        output.push_str(&format!(
            "export const DEFAULT_FETCH_TIMEOUT_MS = {DEFAULT_FETCH_TIMEOUT_MS};\n"
        ));
        output.push_str("export const FORBIDDEN_FETCH_REQUEST_HEADERS = [\n");
        for header in FORBIDDEN_FETCH_REQUEST_HEADERS {
            output.push_str(&format!("  \"{header}\",\n"));
        }
        output.push_str("] as const;\n");
        std::fs::write(directory.join("limits.ts"), output)?;
        Ok(())
    }
}
