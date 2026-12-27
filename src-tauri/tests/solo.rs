// Solo 窗口集成测试：覆盖按形态发出独立窗口请求、拖拽区请求、外观设置与关闭插件同步关窗。

mod common;

use std::fs;
use std::time::Duration;

use anyhow::Context;
use cogx_core::contract::PluginId;
use cogx_core::window_state::solo_state_path;
use cogx_tauri::window::WindowRequest;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::request;
use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;

const SOLO_PLUGIN_HTML: &str = r#"<!DOCTYPE html><html><head><title>Desk Pet</title>
<script id="cogx-meta" type="application/json">{"title":"Desk Pet","defaultMode":"solo","solo":{"width":320,"height":420,"minWidth":200,"minHeight":200,"titlebar":false,"resizable":false,"transparent":true}}</script>
</head><body><p>pet</p></body></html>"#;

// 从窗口请求通道里等待满足条件的一条请求，忽略其它窗口操作。
async fn wait_for_request<F>(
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

// 覆盖：default_mode=solo 的插件打开时发 OpenSolo；内部拖拽请求只转发 StartDragging；关闭时发 CloseSolo。
#[tokio::test]
async fn solo_plugin_opens_independent_window_and_closes_with_plugin() -> anyhow::Result<()> {
    let env = TempEnv::create("solo-window")?;
    env.set_open_on_startup(false)?;
    env.add_plugin("pet", SOLO_PLUGIN_HTML)?;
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

    let solo_request = wait_for_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenSolo { .. })
    })
    .await?
    .context("OpenSolo window request missing")?;
    match solo_request {
        WindowRequest::OpenSolo {
            workspace_id,
            plugin_id,
            plugin_name,
            domain,
            title,
            workspace_root,
            solo,
            ..
        } => {
            assert_eq!(workspace_id.as_str(), "w-00");
            assert_eq!(plugin_id.as_str(), "local.pet");
            assert_eq!(plugin_name.as_str(), "pet");
            assert_eq!(domain, "pet.local.w-00.localhost");
            assert_eq!(title, "Desk Pet");
            assert_eq!(solo.width, 320);
            assert_eq!(solo.height, 420);
            assert!(!solo.titlebar);
            assert!(!solo.resizable);
            assert!(solo.transparent);
            assert!(workspace_root.ends_with("workspace"));
        }
        other => return Err(anyhow::anyhow!("unexpected request: {other:?}")),
    }

    // 插件列表视图展示 Solo 形态与运行状态
    let listed = request(
        &mut host,
        2,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let plugins = listed["result"]["plugins"]
        .as_array()
        .context("plugin list")?;
    let pet = plugins
        .iter()
        .find(|item| item["plugin_id"] == "local.pet")
        .context("pet plugin view")?;
    assert_eq!(pet["meta"]["default_mode"], "solo");

    // 注入脚本拖拽区经 internal.start_dragging 请求宿主拖动 Solo 窗口
    let plugin_token = fetch_plugin_token(port, "pet").await?;
    let mut plugin = connect_ws(port, &host_host).await?;
    let dragging = request(
        &mut plugin,
        1,
        &plugin_token,
        "internal.start_dragging",
        json!({}),
    )
    .await?;
    assert_eq!(dragging["ok"], true);
    let drag_request = wait_for_request(&mut windows, |request| {
        matches!(request, WindowRequest::StartDragging { .. })
    })
    .await?
    .context("StartDragging window request missing")?;
    assert_eq!(
        drag_request,
        WindowRequest::StartDragging {
            window_label: "solo-w-00-local-pet".to_string()
        }
    );

    // 关闭插件会请求关闭对应 Solo 窗口
    let closed = request(
        &mut host,
        3,
        &host_token,
        "plugin.close",
        json!({ "workspace_id": "w-00", "plugin_id": "local.pet" }),
    )
    .await?;
    assert_eq!(closed["ok"], true);
    let close_request = wait_for_request(&mut windows, |request| {
        matches!(request, WindowRequest::CloseSolo { .. })
    })
    .await?
    .context("CloseSolo window request missing")?;
    assert_eq!(
        close_request,
        WindowRequest::CloseSolo {
            domain: "pet.local.w-00.localhost".to_string(),
            window_label: "solo-w-00-local-pet".to_string(),
        }
    );
    Ok(())
}

// 覆盖：Dock 形态插件不会请求 Solo 窗口；拖拽内部请求直接忽略且不产生窗口操作。
#[tokio::test]
async fn dock_plugin_ignores_solo_window_and_drag_request() -> anyhow::Result<()> {
    let env = TempEnv::create("solo-dock-ignore")?;
    env.set_open_on_startup(false)?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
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

    // 清掉工作区窗口请求，确认 Dock 插件没有排入任何 Solo 相关窗口操作
    let mut saw_solo = false;
    while let Ok(Some(request)) =
        tokio::time::timeout(Duration::from_millis(200), windows.recv()).await
    {
        if matches!(
            request,
            WindowRequest::OpenSolo { .. }
                | WindowRequest::CloseSolo { .. }
                | WindowRequest::StartDragging { .. }
        ) {
            saw_solo = true;
        }
    }
    assert!(!saw_solo, "dock plugin should not request solo windows");

    let plugin_token = fetch_plugin_token(port, "alpha").await?;
    let mut plugin = connect_ws(port, &host_host).await?;
    let dragging = request(
        &mut plugin,
        1,
        &plugin_token,
        "internal.start_dragging",
        json!({}),
    )
    .await?;
    assert_eq!(dragging["ok"], true);
    assert!(dragging["result"]["ok"].as_bool().unwrap_or(false));
    assert!(
        windows.try_recv().is_err(),
        "dock drag request should not produce window operations"
    );
    Ok(())
}

// 覆盖：运行中插件列表、外观校验与落盘、形态切换保留令牌与无窗口层时的拒绝分支。
#[tokio::test]
async fn running_plugin_appearance_and_mode_switch() -> anyhow::Result<()> {
    let env = TempEnv::create("solo-appearance")?;
    env.set_open_on_startup(false)?;
    env.add_plugin("pet", SOLO_PLUGIN_HTML)?;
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
    let _ = wait_for_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenSolo { .. })
    })
    .await?;

    let running = request(
        &mut host,
        2,
        &host_token,
        "plugin.runtime.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(running["ok"], true);
    let instances = running["result"]["instances"]
        .as_array()
        .context("running list")?;
    assert_eq!(instances.len(), 1);
    let pet = &instances[0];
    assert_eq!(pet["plugin_id"], "local.pet");
    assert_eq!(pet["mode"], "solo");
    assert_eq!(pet["is_weblet"], false);
    assert_eq!(pet["solo_window"]["titlebar"], false);
    assert_eq!(pet["solo_window"]["transparent"], true);
    assert_eq!(pet["devtools_open"], false);

    let updated = request(
        &mut host,
        3,
        &host_token,
        "plugin.runtime.window.set",
        json!({
            "workspace_id": "w-00",
            "plugin_id": "local.pet",
            "always_on_top": true,
            "click_through": true,
            "titlebar": true,
            "transparent": false
        }),
    )
    .await?;
    assert_eq!(updated["ok"], true);
    let window = &updated["result"]["instance"]["solo_window"];
    assert_eq!(window["always_on_top"], true);
    assert_eq!(window["click_through"], true);
    assert_eq!(window["titlebar"], true);
    assert_eq!(window["transparent"], false);

    let canonical_workspace = fs::canonicalize(&env.workspace)?;
    let plugin_id = PluginId::parse("local.pet")?;
    let state_path = solo_state_path(&canonical_workspace, &plugin_id);
    let raw = fs::read_to_string(&state_path)?;
    let stored: serde_json::Value = serde_json::from_str(&raw)?;
    assert_eq!(stored["solo_window"]["titlebar"], true);
    assert_eq!(stored["solo_window"]["transparent"], false);

    // 未提供的字段保持原值，显式 null 同样视为未提供。
    let untouched = request(
        &mut host,
        4,
        &host_token,
        "plugin.runtime.window.set",
        json!({ "workspace_id": "w-00", "plugin_id": "local.pet", "titlebar": null }),
    )
    .await?;
    assert_eq!(untouched["ok"], true);
    assert_eq!(
        untouched["result"]["instance"]["solo_window"]["titlebar"],
        true
    );

    let bad_titlebar = request(
        &mut host,
        5,
        &host_token,
        "plugin.runtime.window.set",
        json!({ "workspace_id": "w-00", "plugin_id": "local.pet", "titlebar": "yes" }),
    )
    .await?;
    assert_eq!(bad_titlebar["ok"], false);
    assert_eq!(bad_titlebar["error"]["code"], "INVALID_ARGUMENT");
    let bad_transparent = request(
        &mut host,
        6,
        &host_token,
        "plugin.runtime.window.set",
        json!({ "workspace_id": "w-00", "plugin_id": "local.pet", "transparent": 1 }),
    )
    .await?;
    assert_eq!(bad_transparent["ok"], false);
    assert_eq!(bad_transparent["error"]["code"], "INVALID_ARGUMENT");

    let centered = request(
        &mut host,
        7,
        &host_token,
        "plugin.runtime.window.center",
        json!({ "workspace_id": "w-00", "plugin_id": "local.pet" }),
    )
    .await?;
    assert_eq!(centered["ok"], false);
    assert_eq!(centered["error"]["code"], "NOT_SUPPORTED");
    let devtools = request(
        &mut host,
        8,
        &host_token,
        "plugin.runtime.window.devtools",
        json!({ "workspace_id": "w-00", "plugin_id": "local.pet", "open": true }),
    )
    .await?;
    assert_eq!(devtools["ok"], false);
    assert_eq!(devtools["error"]["code"], "NOT_SUPPORTED");

    let switched = request(
        &mut host,
        9,
        &host_token,
        "plugin.runtime.window.switch_mode",
        json!({ "workspace_id": "w-00", "plugin_id": "local.pet", "mode": "dock" }),
    )
    .await?;
    assert_eq!(switched["ok"], true);
    assert_eq!(switched["result"]["ok"], true);
    let closed = wait_for_request(&mut windows, |request| {
        matches!(request, WindowRequest::CloseSolo { .. })
    })
    .await?;
    assert!(closed.is_some());
    let workspace_window = wait_for_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenWorkspace { .. })
    })
    .await?;
    assert!(workspace_window.is_some());

    let dock_appearance = request(
        &mut host,
        10,
        &host_token,
        "plugin.runtime.window.set",
        json!({ "workspace_id": "w-00", "plugin_id": "local.pet", "always_on_top": true }),
    )
    .await?;
    assert_eq!(dock_appearance["ok"], false);
    assert_eq!(dock_appearance["error"]["code"], "NOT_SUPPORTED");
    Ok(())
}
