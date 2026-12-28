// Solo 策略集成测试：覆盖 Solo/Dock 对工作区主窗的唤醒差异与透明窗口声明策略。

mod common;

use std::time::Duration;

use anyhow::Context;
use cogx_tauri::window::WindowRequest;
use common::TempEnv;
use common::connect_ws;
use common::enable_plugin;
use common::request;
use common::wait_for_window_request as wait_for_request;
use serde_json::json;

// 覆盖：工作区未打开时 Solo 插件只加载运行时与独立窗口，不唤醒主窗；随后打开 Dock 插件必须唤醒主窗。
#[tokio::test]
async fn solo_open_does_not_wake_workspace_but_dock_open_does() -> anyhow::Result<()> {
    let env = TempEnv::create("solo-wake-policy")?;
    env.set_open_on_startup(false)?;
    env.add_plugin("pet", common::SOLO_PLUGIN_HTML)?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    enable_plugin(&mut host, &host_token, "local.pet", 1).await?;
    enable_plugin(&mut host, &host_token, "local.alpha", 3).await?;

    // Solo 插件在未打开工作区时可直接打开，只产生 OpenSolo 请求，不请求工作区主窗。
    let solo_opened = request(
        &mut host,
        5,
        &host_token,
        "plugin.open",
        json!({ "workspace_id": "w-00", "plugin_id": "local.pet" }),
    )
    .await?;
    assert_eq!(solo_opened["ok"], true);
    let solo_request = wait_for_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenSolo { .. })
    })
    .await?
    .context("OpenSolo window request missing")?;
    assert!(matches!(solo_request, WindowRequest::OpenSolo { .. }));
    let mut woke_workspace = false;
    while let Ok(Some(window_request)) =
        tokio::time::timeout(Duration::from_millis(150), windows.recv()).await
    {
        if matches!(window_request, WindowRequest::OpenWorkspace { .. }) {
            woke_workspace = true;
        }
    }
    assert!(
        !woke_workspace,
        "solo open must not wake workspace main window"
    );

    // 工作区主窗未打开，列表状态仍为未打开；运行时已由 Solo 窗口加载，运行中列表可用。
    let listed = request(&mut host, 6, &host_token, "workspace.list", json!({})).await?;
    assert_eq!(listed["ok"], true);
    let workspaces = listed["result"]["workspaces"]
        .as_array()
        .context("workspaces")?;
    assert_eq!(workspaces[0]["open"], false);
    let running = request(
        &mut host,
        7,
        &host_token,
        "plugin.runtime.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(running["ok"], true);
    let instances = running["result"]["instances"]
        .as_array()
        .context("running list")?;
    assert!(
        instances
            .iter()
            .any(|item| item["plugin_id"] == "local.pet")
    );

    // 同一工作区再打开 Dock 插件，即使运行时已存在也必须唤醒工作区主窗。
    let dock_opened = request(
        &mut host,
        8,
        &host_token,
        "plugin.open",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha" }),
    )
    .await?;
    assert_eq!(dock_opened["ok"], true);
    let workspace_window = wait_for_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenWorkspace { .. })
    })
    .await?
    .context("OpenWorkspace window request missing for dock plugin")?;
    assert!(matches!(
        workspace_window,
        WindowRequest::OpenWorkspace { .. }
    ));
    let listed_after = request(&mut host, 9, &host_token, "workspace.list", json!({})).await?;
    assert_eq!(listed_after["result"]["workspaces"][0]["open"], true);
    Ok(())
}

// 覆盖：任意 Solo 插件（含未声明透明背景的一般插件）都可以由用户开启透明背景。
#[tokio::test]
async fn undeclared_plugin_solo_window_can_enable_transparency() -> anyhow::Result<()> {
    let env = TempEnv::create("solo-opaque-policy")?;
    env.set_open_on_startup(false)?;
    env.add_plugin("plain", common::OPAQUE_SOLO_PLUGIN_HTML)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    enable_plugin(&mut host, &host_token, "local.plain", 1).await?;
    let opened = request(
        &mut host,
        3,
        &host_token,
        "plugin.open",
        json!({ "workspace_id": "w-00", "plugin_id": "local.plain" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    let open_request = wait_for_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenSolo { .. })
    })
    .await?
    .context("OpenSolo window request missing")?;
    match open_request {
        WindowRequest::OpenSolo { solo, .. } => assert!(!solo.transparent),
        other => return Err(anyhow::anyhow!("unexpected request: {other:?}")),
    }

    let updated = request(
        &mut host,
        4,
        &host_token,
        "plugin.runtime.window.set",
        json!({
            "workspace_id": "w-00",
            "plugin_id": "local.plain",
            "transparent": true
        }),
    )
    .await?;
    assert_eq!(updated["ok"], true);
    assert_eq!(updated["result"]["instance"]["transparent_allowed"], true);
    assert_eq!(
        updated["result"]["instance"]["solo_window"]["transparent"],
        true
    );
    Ok(())
}
