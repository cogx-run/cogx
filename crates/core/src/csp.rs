/// 插件域 CSP：允许加载外部静态资源（样式、图片、媒体、字体），但拒绝外部脚本与外部 iframe；
/// `connect-src` 只放行自身与宿主 WS，禁止脚本原生网络出口，强迫走 `cogx.fetch`。
pub fn plugin_csp(port: u16) -> String {
    format!(
        "default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline' https: http:; img-src 'self' data: blob: https: http:; media-src 'self' data: blob: https: http:; font-src 'self' data: blob: https: http:; worker-src 'self' blob:; connect-src 'self' ws://cogx.localhost:{port}; frame-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'self' http://cogx.localhost:{port}"
    )
}

/// 宿主域 CSP：允许嵌入插件子域 iframe，禁止宿主页被任何页面嵌入。
pub fn host_csp(port: u16) -> String {
    format!(
        "default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: http://*.localhost:*; media-src 'self' data: blob:; font-src 'self' data: blob:; worker-src 'self' blob:; connect-src 'self' ws://cogx.localhost:{port}; frame-src http://*.localhost:*; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
    )
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::host_csp;
    use super::plugin_csp;

    // 覆盖：插件 CSP 覆盖各资源指令、WS 地址与允许宿主域嵌入。
    #[test]
    fn plugin_policy_covers_ws_and_host_frame_ancestor() {
        let policy = plugin_csp(43123);
        assert!(policy.contains("default-src 'self'"));
        assert!(policy.contains("script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval';"));
        assert!(policy.contains("style-src 'self' 'unsafe-inline' https: http:"));
        assert!(policy.contains("img-src 'self' data: blob: https: http:"));
        assert!(policy.contains("media-src 'self' data: blob: https: http:"));
        assert!(policy.contains("font-src 'self' data: blob: https: http:"));
        assert!(policy.contains("worker-src 'self' blob:"));
        assert!(policy.contains("connect-src 'self' ws://cogx.localhost:43123;"));
        assert!(policy.contains("frame-src 'self'"));
        assert!(!policy.contains("script-src 'self' 'unsafe-inline' https:"));
        assert!(!policy.contains("frame-src https:"));
        assert!(policy.contains("form-action 'none'"));
        assert!(policy.contains("base-uri 'none'"));
        assert!(policy.contains("frame-ancestors 'self' http://cogx.localhost:43123"));
        assert!(!policy.contains("w-00.localhost"));
    }

    // 覆盖：宿主 CSP 放行插件 iframe 子域，但禁止被任何页面嵌入。
    #[test]
    fn host_policy_allows_plugin_frames_but_blocks_ancestors() {
        let policy = host_csp(43123);
        assert!(policy.contains("connect-src 'self' ws://cogx.localhost:43123"));
        assert!(policy.contains("img-src 'self' data: blob: http://*.localhost:*"));
        assert!(policy.contains("frame-src http://*.localhost:*"));
        assert!(policy.contains("frame-ancestors 'none'"));
    }
}
