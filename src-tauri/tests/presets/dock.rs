use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::request;
use crate::common::wait_for_window_request;
use anyhow::Context;
use cogx_tauri::window::WindowRequest;
use serde_json::Value;
use serde_json::json;

// 覆盖：程序坞配置默认值、保存时过滤非法与重复排序项并写入 dock.json。
#[tokio::test]
async fn dock_config_sanitizes_and_persists() -> anyhow::Result<()> {
    let env = TempEnv::create("dock-config")?;
    env.set_open_on_startup(false)?;
    let server = env.start().await?;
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

    let default_dock = request(
        &mut host,
        2,
        &host_token,
        "dock.get",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(default_dock["result"]["dock"]["detached"], false);
    assert_eq!(default_dock["result"]["dock"]["edge"], "left");
    assert_eq!(default_dock["result"]["dock"]["transparent"], true);
    assert_eq!(default_dock["result"]["dock"]["titlebar"], false);
    assert_eq!(
        default_dock["result"]["dock"]["items"]
            .as_array()
            .map(Vec::len),
        Some(0)
    );

    let saved = request(
        &mut host,
        3,
        &host_token,
        "dock.save",
        json!({
            "workspace_id": "w-00",
            "dock": {
                "detached": false,
                "edge": "left",
                "items": [
                    { "kind": "preset", "id": "p-00" },
                    { "kind": "plugin", "id": "local.alpha" },
                    { "kind": "plugin", "id": "bad id" },
                    { "kind": "preset", "id": "p-00" }
                ]
            }
        }),
    )
    .await?;
    assert_eq!(saved["ok"], true);
    let items = saved["result"]["dock"]["items"]
        .as_array()
        .context("dock items")?;
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["kind"], "preset");
    assert_eq!(items[0]["id"], "p-00");
    assert_eq!(items[1]["id"], "local.alpha");

    let raw = std::fs::read_to_string(env.workspace.join(".cogx").join("dock.json"))?;
    let persisted: Value = serde_json::from_str(&raw)?;
    assert_eq!(persisted["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(persisted["detached"], false);

    let detached = request(
        &mut host,
        4,
        &host_token,
        "dock.save",
        json!({
            "workspace_id": "w-00",
            "dock": {
                "detached": true,
                "edge": "left",
                "items": persisted["items"]
            }
        }),
    )
    .await?;
    assert_eq!(detached["ok"], true);
    assert_eq!(detached["result"]["dock"]["detached"], true);
    let raw = std::fs::read_to_string(env.workspace.join(".cogx").join("dock.json"))?;
    let persisted: Value = serde_json::from_str(&raw)?;
    assert_eq!(persisted["detached"], true);

    let appearance = request(
        &mut host,
        5,
        &host_token,
        "dock.save",
        json!({
            "workspace_id": "w-00",
            "dock": {
                "detached": true,
                "edge": "left",
                "items": persisted["items"],
                "transparent": false,
                "titlebar": true
            }
        }),
    )
    .await?;
    assert_eq!(appearance["ok"], true);
    assert_eq!(appearance["result"]["dock"]["transparent"], false);
    assert_eq!(appearance["result"]["dock"]["titlebar"], true);
    let raw = std::fs::read_to_string(env.workspace.join(".cogx").join("dock.json"))?;
    let persisted: Value = serde_json::from_str(&raw)?;
    assert_eq!(persisted["transparent"], false);
    assert_eq!(persisted["titlebar"], true);
    Ok(())
}

// 覆盖：主窗未打开时先拆出独立坞再停靠回侧栏，依次关闭独立坞并请求打开工作区主窗。
#[tokio::test]
async fn dock_attach_closes_dock_window_and_opens_workspace() -> anyhow::Result<()> {
    let env = TempEnv::create("dock-attach-order")?;
    env.set_open_on_startup(false)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let detached = request(
        &mut host,
        1,
        &host_token,
        "dock.save",
        json!({ "workspace_id": "w-00", "dock": { "detached": true, "edge": "left", "items": [] } }),
    )
    .await?;
    assert_eq!(detached["ok"], true);
    let open_dock = wait_for_window_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenDock { .. })
    })
    .await?;
    assert!(open_dock.is_some());

    let attached = request(
        &mut host,
        2,
        &host_token,
        "dock.save",
        json!({ "workspace_id": "w-00", "dock": { "detached": false, "edge": "left", "items": [] } }),
    )
    .await?;
    assert_eq!(attached["ok"], true);
    let first = wait_for_window_request(&mut windows, |request| {
        matches!(
            request,
            WindowRequest::OpenWorkspace { .. } | WindowRequest::CloseDock { .. }
        )
    })
    .await?;
    assert!(matches!(first, Some(WindowRequest::CloseDock { .. })));
    let second = wait_for_window_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenWorkspace { .. })
    })
    .await?;
    assert!(matches!(second, Some(WindowRequest::OpenWorkspace { .. })));
    Ok(())
}
