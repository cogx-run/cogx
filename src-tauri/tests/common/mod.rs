// 集成测试共享辅助：临时环境、HTTP/WS 请求与日志读取。
#![allow(dead_code, unused_imports)]

use std::time::Duration;

use cogx_tauri::window::WindowRequest;
use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;

mod env;
mod http;
mod logs;
mod ws;

pub use env::TempEnv;
pub use http::RawResponse;
pub use http::build_zip_bytes;
pub use http::decode_chunked;
pub use http::extract_bootstrap;
pub use http::http_request;
pub use http::http_request_with_body;
pub use http::parse_response;
pub use logs::count_log_records;
pub use logs::has_error_log;
pub use logs::has_log_record;
pub use logs::read_startup_logs;
pub use logs::read_system_logs;
pub use ws::WsStream;
pub use ws::connect_ws;
pub use ws::fetch_plugin_token;
pub use ws::plugin_host;
pub use ws::recv_json;
pub use ws::recv_response;
pub use ws::recv_wire;
pub use ws::request;
pub use ws::request_with_binary_payload;
pub use ws::request_with_payload;
pub use ws::send_request;
pub use ws::send_request_binary;
pub use ws::send_wire;

pub const PLUGIN_INDEX: &str =
    "<!DOCTYPE html><html><head><title>Plugin</title></head><body><h1>Plugin</h1></body></html>";

/// 声明透明背景与自绘标题栏的 Solo 测试插件。
pub const SOLO_PLUGIN_HTML: &str = r#"<!DOCTYPE html><html><head><title>Desk Pet</title>
<script id="cogx-meta" type="application/json">{"title":"Desk Pet","defaultMode":"solo","solo":{"width":320,"height":420,"minWidth":200,"minHeight":200,"titlebar":false,"resizable":false,"transparent":true}}</script>
</head><body><p>pet</p></body></html>"#;

/// 未声明透明背景、自绘标题栏的 Solo 测试插件。
pub const OPAQUE_SOLO_PLUGIN_HTML: &str = r#"<!DOCTYPE html><html><head><title>Plain Panel</title>
<script id="cogx-meta" type="application/json">{"title":"Plain Panel","defaultMode":"solo","solo":{"width":320,"height":420,"minWidth":200,"minHeight":200,"titlebar":false,"resizable":false,"transparent":false}}</script>
</head><body><p>plain</p></body></html>"#;

/// 收藏并启用测试插件，满足 plugin.open 的前置条件；请求编号成对递增。
pub async fn enable_plugin(
    host: &mut WsStream,
    token: &str,
    plugin_id: &str,
    request_id: u64,
) -> anyhow::Result<()> {
    let favorited = request(
        host,
        request_id,
        token,
        "plugin.set",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "favorited": true }),
    )
    .await?;
    assert_eq!(favorited["ok"], true);
    let enabled = request(
        host,
        request_id + 1,
        token,
        "plugin.set",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "enabled": true }),
    )
    .await?;
    assert_eq!(enabled["ok"], true);
    Ok(())
}

/// 从窗口请求通道里等待满足条件的一条请求，忽略其它窗口操作。
pub async fn wait_for_window_request<F>(
    receiver: &mut UnboundedReceiver<WindowRequest>,
    mut predicate: F,
) -> anyhow::Result<Option<WindowRequest>>
where
    F: FnMut(&WindowRequest) -> bool,
{
    for _ in 0..12 {
        match tokio::time::timeout(Duration::from_millis(500), receiver.recv()).await {
            Ok(Some(request)) => {
                if predicate(&request) {
                    return Ok(Some(request));
                }
            }
            _ => break,
        }
    }
    Ok(None)
}
