// 工作区标签恢复集成测试：覆盖保留标签偏好、关闭工作区再打开后标签与插件内容恢复。

mod common;

use anyhow::Context;
use cogx_tauri::window::WindowRequest;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::http_request;
use common::request;
use common::wait_for_window_request;
use serde_json::Value;
use serde_json::json;

const ALPHA_HTML: &str = r#"<!DOCTYPE html><html><head><title>Alpha</title>
<script id="cogx-meta" type="application/json">{"title":"Alpha","defaultMode":"dock"}</script>
</head><body>alpha</body></html>"#;

// 读取工作区当前标签列表。
async fn workspace_tabs(
    host: &mut common::WsStream,
    host_token: &str,
    request_id: u64,
) -> anyhow::Result<Value> {
    let response = request(
        host,
        request_id,
        host_token,
        "workspace.tabs.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    Ok(response["result"]["tabs"].clone())
}

// 覆盖：保留标签开启时，关闭工作区再打开后插件标签恢复且插件实例处于运行状态、页面可加载。
#[tokio::test]
async fn keep_tabs_restores_plugin_tab_and_running_instance() -> anyhow::Result<()> {
    let env = TempEnv::create("tabs-restore")?;
    env.set_open_on_startup(false)?;
    env.write_plugin_source("alpha", ALPHA_HTML)?;
    let server = env.start().await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    request(
        &mut host,
        1,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let added = request(
        &mut host,
        2,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "added": true }),
    )
    .await?;
    assert_eq!(added["ok"], true);
    let enabled = request(
        &mut host,
        3,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "enabled": true }),
    )
    .await?;
    assert_eq!(enabled["ok"], true);
    let updated = request(
        &mut host,
        4,
        &host_token,
        "workspace.update",
        json!({ "workspace_id": "w-00", "keep_tabs_on_close": true }),
    )
    .await?;
    assert_eq!(updated["ok"], true);

    let ran = request(
        &mut host,
        5,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "mode": "dock" }),
    )
    .await?;
    assert_eq!(ran["ok"], true);
    let tabs = workspace_tabs(&mut host, &host_token, 6).await?;
    assert!(
        tabs.as_array()
            .context("tabs")?
            .iter()
            .any(|tab| tab["tab_id"] == "plugin:local.alpha")
    );

    let closed = request(
        &mut host,
        7,
        &host_token,
        "workspace.close",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(closed["ok"], true);

    let reopened = request(
        &mut host,
        8,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(reopened["ok"], true);
    let tabs = workspace_tabs(&mut host, &host_token, 9).await?;
    assert!(
        tabs.as_array()
            .context("tabs")?
            .iter()
            .any(|tab| tab["tab_id"] == "plugin:local.alpha")
    );
    let instances = request(
        &mut host,
        10,
        &host_token,
        "plugin.instances.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(instances["ok"], true);
    let alpha = instances["result"]["instances"]
        .as_array()
        .context("instances")?
        .iter()
        .find(|item| item["plugin_id"] == "local.alpha")
        .context("alpha instance should be running after restore")?;
    assert_eq!(alpha["mode"], "dock");
    let token = fetch_plugin_token(port, "alpha").await?;
    let page = http_request(
        port,
        "GET",
        Some(&format!("alpha.local.w-00.localhost:{port}")),
        "/",
        &[],
    )
    .await?;
    assert_eq!(page.status, 200);
    assert!(page.body_text()?.contains(token.as_str()));
    Ok(())
}

// 覆盖：联动关闭所有插件时关闭主窗并终止工作区内全部插件实例、关闭分屏预设与独立窗口。
#[tokio::test]
async fn close_with_plugins_stops_workspace_instances_and_preset() -> anyhow::Result<()> {
    let env = TempEnv::create("close-with-plugins")?;
    env.set_open_on_startup(false)?;
    env.write_plugin_source("alpha", ALPHA_HTML)?;
    env.write_plugin_source("beta", ALPHA_HTML)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    request(
        &mut host,
        1,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    for (index, plugin_id) in ["local.alpha", "local.beta"].iter().enumerate() {
        let base = 2 + (index as u64) * 2;
        let added = request(
            &mut host,
            base,
            &host_token,
            "plugin.update",
            json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "added": true }),
        )
        .await?;
        assert_eq!(added["ok"], true);
        let enabled = request(
            &mut host,
            base + 1,
            &host_token,
            "plugin.update",
            json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "enabled": true }),
        )
        .await?;
        assert_eq!(enabled["ok"], true);
    }
    let saved = request(
        &mut host,
        6,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "双屏",
                "mode": "dock",
                "layout": "two",
                "panel_slots": ["local.alpha", null],
                "solo_slots": []
            }
        }),
    )
    .await?;
    assert_eq!(saved["ok"], true);
    let opened = request(
        &mut host,
        7,
        &host_token,
        "preset.run",
        json!({ "workspace_id": "w-00", "preset_id": "p-00", "mode": "dock" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    let solo = request(
        &mut host,
        8,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": "local.beta", "mode": "solo" }),
    )
    .await?;
    assert_eq!(solo["ok"], true);

    let closed = request(
        &mut host,
        9,
        &host_token,
        "workspace.close",
        json!({ "workspace_id": "w-00", "stop_plugins": true }),
    )
    .await?;
    assert_eq!(closed["ok"], true);
    let instances = request(
        &mut host,
        10,
        &host_token,
        "plugin.instances.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(instances["ok"], true);
    assert_eq!(
        instances["result"]["instances"].as_array().map(Vec::len),
        Some(0)
    );
    let presets = request(
        &mut host,
        11,
        &host_token,
        "preset.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(presets["result"]["presets"][0]["running"], false);
    let tabs = workspace_tabs(&mut host, &host_token, 12).await?;
    assert_eq!(tabs.as_array().map(Vec::len), Some(0));
    let closed_solo = wait_for_window_request(&mut windows, |request| {
        matches!(request, WindowRequest::CloseSolo { .. })
    })
    .await?;
    assert!(closed_solo.is_some());
    Ok(())
}

// 覆盖：默认关闭工作区主窗（不传 stop_plugins）只结束主窗内 Dock 插件，Solo 插件继续运行。
#[tokio::test]
async fn default_close_keeps_solo_plugin_running() -> anyhow::Result<()> {
    let env = TempEnv::create("close-default")?;
    env.set_open_on_startup(false)?;
    env.write_plugin_source("beta", ALPHA_HTML)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    request(
        &mut host,
        1,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let added = request(
        &mut host,
        2,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.beta", "added": true }),
    )
    .await?;
    assert_eq!(added["ok"], true);
    let enabled = request(
        &mut host,
        3,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.beta", "enabled": true }),
    )
    .await?;
    assert_eq!(enabled["ok"], true);
    let solo = request(
        &mut host,
        4,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": "local.beta", "mode": "solo" }),
    )
    .await?;
    assert_eq!(solo["ok"], true);
    let closed = request(
        &mut host,
        5,
        &host_token,
        "workspace.close",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(closed["ok"], true);
    let instances = request(
        &mut host,
        6,
        &host_token,
        "plugin.instances.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(instances["ok"], true);
    assert_eq!(
        instances["result"]["instances"].as_array().map(Vec::len),
        Some(1)
    );
    let closed_solo = wait_for_window_request(&mut windows, |request| {
        matches!(request, WindowRequest::CloseSolo { .. })
    })
    .await?;
    assert!(closed_solo.is_none());
    Ok(())
}
