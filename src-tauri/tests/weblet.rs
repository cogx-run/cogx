// Weblet 集成测试：覆盖强制 Solo 窗口请求、插件本地文件分块代读与拖拽区禁用。

mod common;

use anyhow::Context;
use cogx_tauri::window::WindowRequest;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::request;
use common::request_with_payload;
use common::wait_for_window_request as wait_for_request;
use serde_json::json;

const WEBLET_PLUGIN_HTML: &str = r#"<!DOCTYPE html><html><head><title>Site</title>
<script id="cogx-meta" type="application/json">{"title":"Site","defaultMode":"dock","weblet":{"url":"https://example.com","openExternal":["accounts.example.com","*.auth.example.com"]}}</script>
</head><body><div id="app">injected</div></body></html>"#;

// 覆盖：声明 weblet.url 的插件被强制按 Solo 打开并携带 Weblet 声明，内部文件代读可用且拒绝拖拽。
#[tokio::test]
async fn weblet_opens_solo_request_and_reads_local_files() -> anyhow::Result<()> {
    let env = TempEnv::create("weblet")?;
    env.disable_startup_plugins()?;
    let plugin_dir = env.add_plugin("site", WEBLET_PLUGIN_HTML)?;
    std::fs::create_dir_all(plugin_dir.join("assets"))?;
    std::fs::write(plugin_dir.join("assets").join("data.txt"), b"hello")?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let opened = request(
        &mut host,
        1,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    let plugin_opened = request(
        &mut host,
        99,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": "local.site" }),
    )
    .await?;
    assert_eq!(plugin_opened["ok"], true);

    let open_request = wait_for_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenSolo { .. })
    })
    .await?
    .context("OpenSolo window request missing")?;
    match open_request {
        WindowRequest::OpenSolo {
            plugin_id,
            weblet,
            solo,
            ..
        } => {
            assert_eq!(plugin_id.as_str(), "local.site");
            let weblet = weblet.context("weblet meta missing")?;
            assert_eq!(weblet.url, "https://example.com");
            assert_eq!(weblet.open_external.len(), 2);
            assert!(solo.titlebar);
            assert!(!solo.transparent);
        }
        other => return Err(anyhow::anyhow!("unexpected request: {other:?}")),
    }

    // 列表视图固定展示 solo 形态
    let listed = request(
        &mut host,
        2,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let plugins = listed["data"]["items"].as_array().context("plugin list")?;
    let site = plugins
        .iter()
        .find(|item| item["plugin_id"] == "local.site")
        .context("site plugin view")?;
    assert!(site["meta"]["weblet"]["url"].is_string());

    // 与分发层一致的内部文件代读：按偏移分块返回原始字节
    let token = fetch_plugin_token(port, "site").await?;
    let mut ws = connect_ws(port, &host_host).await?;
    let (response, payload) = request_with_payload(
        &mut ws,
        1,
        &token,
        "internal.weblet_local_fetch",
        json!({ "path": "assets/data.txt", "offset": 0 }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    assert_eq!(response["data"]["status"], 200);
    assert_eq!(response["data"]["size"], 5);
    assert_eq!(response["data"]["chunk_length"], 5);
    assert_eq!(response["data"]["eof"], true);
    assert_eq!(payload, b"hello");

    let (response, payload) = request_with_payload(
        &mut ws,
        2,
        &token,
        "internal.weblet_local_fetch",
        json!({ "path": "assets/data.txt", "offset": 3 }),
    )
    .await?;
    assert_eq!(response["data"]["status"], 200);
    assert_eq!(response["data"]["chunk_length"], 2);
    assert_eq!(response["data"]["eof"], true);
    assert_eq!(payload, b"lo");

    // 越界与点文件路径按 404 返回
    for path in ["../secret.txt", ".env"] {
        let (response, payload) = request_with_payload(
            &mut ws,
            3,
            &token,
            "internal.weblet_local_fetch",
            json!({ "path": path, "offset": 0 }),
        )
        .await?;
        assert_eq!(response["data"]["status"], 404);
        assert!(payload.is_empty());
    }

    // Weblet 不参与拖拽区，拖拽区请求被忽略
    let dragging = request(&mut ws, 4, &token, "internal.start_dragging", json!({})).await?;
    assert_eq!(dragging["ok"], true);
    while let Ok(request) = windows.try_recv() {
        assert!(
            matches!(request, WindowRequest::SyncShortcuts),
            "unexpected window request: {request:?}"
        );
    }

    // Weblet 不提供窗口控制
    let window_state = request(&mut ws, 5, &token, "window.state", json!({})).await?;
    assert_eq!(window_state["ok"], false);
    assert_eq!(window_state["error"]["code"], "NOT_SUPPORTED");
    Ok(())
}

// 覆盖：Weblet capability 只保留 IPC 通信权限，不再开放原生脚本求值命令。
#[test]
fn weblet_capability_declares_ipc_permissions_only() {
    let capability = include_str!("../capabilities/weblet.json");
    assert!(capability.contains("allow-cogx-ipc"));
    assert!(capability.contains("allow-cogx-ipc-open"));
    assert!(!capability.contains("allow-cogx-eval-script"));
    let manifest = include_str!("../build.rs");
    assert!(!manifest.contains("cogx_eval_script"));
}
