/// 插件域 CSP：`'self'` 精确到当前插件域，`connect-src` 显式包含宿主 WS 地址，
/// `frame-ancestors` 只允许控制中心域、所属工作区域与同源页面嵌入。
pub fn plugin_csp(port: u16, workspace_id: &str) -> String {
    format!(
        "default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' data: blob:; font-src 'self' data: blob:; worker-src 'self' blob:; connect-src 'self' ws://cogx.localhost:{port}; form-action 'none'; base-uri 'none'; frame-ancestors 'self' http://cogx.localhost:{port} http://{workspace_id}.localhost:{port}"
    )
}

/// 宿主域 CSP：允许嵌入插件子域 iframe，禁止宿主页被任何页面嵌入。
pub fn host_csp(port: u16) -> String {
    format!(
        "default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' data: blob:; font-src 'self' data: blob:; worker-src 'self' blob:; connect-src 'self' ws://cogx.localhost:{port}; frame-src http://*.localhost:*; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
    )
}

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::host_csp;
    use super::plugin_csp;

    // 覆盖：插件 CSP 覆盖各资源指令、WS 地址与允许宿主嵌入（控制中心域 + 所属工作区域）。
    #[test]
    fn plugin_policy_covers_ws_and_host_frame_ancestor() {
        let policy = plugin_csp(43123, "w-00");
        assert!(policy.contains("default-src 'self'"));
        assert!(policy.contains("script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'"));
        assert!(policy.contains("style-src 'self' 'unsafe-inline'"));
        assert!(policy.contains("img-src 'self' data: blob:"));
        assert!(policy.contains("media-src 'self' data: blob:"));
        assert!(policy.contains("font-src 'self' data: blob:"));
        assert!(policy.contains("worker-src 'self' blob:"));
        assert!(policy.contains("connect-src 'self' ws://cogx.localhost:43123"));
        assert!(policy.contains("form-action 'none'"));
        assert!(policy.contains("base-uri 'none'"));
        assert!(policy.contains(
            "frame-ancestors 'self' http://cogx.localhost:43123 http://w-00.localhost:43123"
        ));
    }

    // 覆盖：宿主 CSP 放行插件 iframe 子域，但禁止被任何页面嵌入。
    #[test]
    fn host_policy_allows_plugin_frames_but_blocks_ancestors() {
        let policy = host_csp(43123);
        assert!(policy.contains("connect-src 'self' ws://cogx.localhost:43123"));
        assert!(policy.contains("frame-src http://*.localhost:*"));
        assert!(policy.contains("frame-ancestors 'none'"));
    }
}
