use super::recv_window_request;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::recv_response;
use crate::common::request;
use crate::common::send_request;
use cogx_tauri::window::WindowRequest;
use serde_json::Value;
use serde_json::json;
use std::fs;
use std::time::Duration;

// 覆盖：启动偏好按条目执行，缺省、无启用条目或失败时回退控制中心。
#[tokio::test]
async fn startup_preferences_decide_startup_windows() -> anyhow::Result<()> {
    // 默认：控制中心开启且无条目，不打开任何工作区
    let default_env = TempEnv::create("startup-default")?;
    default_env.disable_startup_plugins()?;
    let (default_server, mut default_rx) = default_env.start_with_windows(5).await?;
    assert!(
        default_server
            .state
            .core
            .call_blocking(|core| core.should_open_startup_control())?
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(default_rx.try_recv().is_err());
    let default_workspaces = default_server
        .state
        .core
        .call_blocking(|core| core.list_workspaces())??;
    assert_eq!(default_workspaces.len(), 1);
    assert!(!default_workspaces[0].open);

    // 关闭控制中心并启用工作区条目：打开工作区且不显示控制中心
    let workspace_env = TempEnv::create("startup-workspace")?;
    workspace_env.disable_startup_plugins()?;
    workspace_env.write_settings(&json!({
        "startup": {
            "open_control_center": false,
            "entries": [
                { "enabled": true, "workspace_id": "w-00", "target": null }
            ]
        }
    }))?;
    let (workspace_server, mut workspace_rx) = workspace_env.start_with_windows(5).await?;
    let first = recv_window_request(&mut workspace_rx).await?;
    match first {
        WindowRequest::OpenWorkspace { workspace_id, .. } => {
            assert_eq!(workspace_id.as_str(), "w-00");
        }
        other => return Err(anyhow::anyhow!("unexpected startup request: {other:?}")),
    }
    assert!(
        !workspace_server
            .state
            .core
            .call_blocking(|core| core.should_open_startup_control())?
    );
    let workspaces = workspace_server
        .state
        .core
        .call_blocking(|core| core.list_workspaces())??;
    assert!(workspaces[0].open);

    // 控制中心开启并启用条目：既打开工作区也显示控制中心
    let both_env = TempEnv::create("startup-both")?;
    both_env.disable_startup_plugins()?;
    both_env.write_settings(&json!({
        "startup": {
            "open_control_center": true,
            "entries": [
                { "enabled": true, "workspace_id": "w-00", "target": null }
            ]
        }
    }))?;
    let (both_server, mut both_rx) = both_env.start_with_windows(5).await?;
    let both_first = recv_window_request(&mut both_rx).await?;
    assert!(matches!(both_first, WindowRequest::OpenWorkspace { .. }));
    assert!(
        both_server
            .state
            .core
            .call_blocking(|core| core.should_open_startup_control())?
    );

    // 条目全部未启用：等同没有条目，回退控制中心且不打开工作区
    let disabled_env = TempEnv::create("startup-disabled")?;
    disabled_env.disable_startup_plugins()?;
    disabled_env.write_settings(&json!({
        "startup": {
            "open_control_center": false,
            "entries": [
                { "enabled": false, "workspace_id": "w-00", "target": null }
            ]
        }
    }))?;
    let (disabled_server, mut disabled_rx) = disabled_env.start_with_windows(5).await?;
    assert!(
        disabled_server
            .state
            .core
            .call_blocking(|core| core.should_open_startup_control())?
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(disabled_rx.try_recv().is_err());

    // 工作区不存在：启动失败后回退控制中心
    let missing_env = TempEnv::create("startup-missing")?;
    missing_env.disable_startup_plugins()?;
    missing_env.write_settings(&json!({
        "startup": {
            "open_control_center": false,
            "entries": [
                { "enabled": true, "workspace_id": "w-99", "target": null }
            ]
        }
    }))?;
    let (missing_server, mut missing_rx) = missing_env.start_with_windows(5).await?;
    assert!(
        missing_server
            .state
            .core
            .call_blocking(|core| core.should_open_startup_control())?
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(missing_rx.try_recv().is_err());

    // 插件目标标识非法：启动失败后回退控制中心
    let invalid_env = TempEnv::create("startup-invalid")?;
    invalid_env.disable_startup_plugins()?;
    invalid_env.write_settings(&json!({
        "startup": {
            "open_control_center": false,
            "entries": [
                {
                    "enabled": true,
                    "workspace_id": "w-00",
                    "target": { "kind": "plugin", "target_id": "bad id" }
                }
            ]
        }
    }))?;
    let (invalid_server, mut invalid_rx) = invalid_env.start_with_windows(5).await?;
    assert!(
        invalid_server
            .state
            .core
            .call_blocking(|core| core.should_open_startup_control())?
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(invalid_rx.try_recv().is_err());
    Ok(())
}

// 覆盖：全局启动偏好与工作区随主窗启动目标的读写接口。
#[tokio::test]
async fn settings_and_workspace_startup_api() -> anyhow::Result<()> {
    let env = TempEnv::create("settings-api")?;
    env.disable_startup_plugins()?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let initial = request(&mut host, 1, &host_token, "settings.get", json!({})).await?;
    assert_eq!(initial["ok"], true);
    assert_eq!(
        initial["result"]["settings"]["startup"]["open_control_center"],
        true
    );
    assert_eq!(
        initial["result"]["settings"]["startup"]["entries"]
            .as_array()
            .map(|items| items.len()),
        Some(0)
    );

    let updated = request(
        &mut host,
        2,
        &host_token,
        "settings.update",
        json!({
            "startup": {
                "open_control_center": false,
                "entries": [
                    {
                        "enabled": true,
                        "workspace_id": "w-00",
                        "target": { "kind": "preset", "target_id": "p-00" }
                    }
                ]
            }
        }),
    )
    .await?;
    assert_eq!(updated["ok"], true);
    assert_eq!(
        updated["result"]["settings"]["startup"]["open_control_center"],
        false
    );
    assert_eq!(
        updated["result"]["settings"]["startup"]["entries"][0]["workspace_id"],
        "w-00"
    );
    assert_eq!(
        updated["result"]["settings"]["startup"]["entries"][0]["target"]["kind"],
        "preset"
    );
    let saved: Value = serde_json::from_str(&fs::read_to_string(env.settings_path())?)?;
    assert_eq!(saved["startup"]["open_control_center"], false);
    assert_eq!(
        saved["startup"]["entries"][0]["target"]["target_id"],
        "p-00"
    );
    assert_eq!(saved["developer_mode"], false);

    // 开发者模式落盘并广播给宿主窗口；推送可能先于响应到达，用 recv_response 一并收集
    send_request(
        &mut host,
        6,
        &host_token,
        "settings.update",
        json!({ "developer_mode": true }),
    )
    .await?;
    let (developer, pushes) = recv_response(&mut host, 6).await?;
    assert_eq!(developer["ok"], true);
    assert_eq!(developer["result"]["settings"]["developer_mode"], true);
    let saved: Value = serde_json::from_str(&fs::read_to_string(env.settings_path())?)?;
    assert_eq!(saved["developer_mode"], true);
    let push = pushes
        .iter()
        .find(|item| item["event"] == "developer-mode-changed")
        .ok_or_else(|| anyhow::anyhow!("developer-mode-changed push missing"))?;
    assert_eq!(push["data"]["enabled"], true);

    // 语言收口到全局设置：settings.update 写入 language 并广播 language-changed
    send_request(
        &mut host,
        7,
        &host_token,
        "settings.update",
        json!({ "language": "en" }),
    )
    .await?;
    let (language, language_pushes) = recv_response(&mut host, 7).await?;
    assert_eq!(language["ok"], true);
    assert_eq!(language["result"]["settings"]["language"], "en");
    let saved: Value = serde_json::from_str(&fs::read_to_string(env.settings_path())?)?;
    assert_eq!(saved["language"], "en");
    let language_push = language_pushes
        .iter()
        .find(|item| item["event"] == "language-changed")
        .ok_or_else(|| anyhow::anyhow!("language-changed push missing"))?;
    assert_eq!(language_push["data"]["language"], "en");

    let bad_startup = request(
        &mut host,
        3,
        &host_token,
        "settings.update",
        json!({
            "startup": {
                "open_control_center": false,
                "entries": [
                    {
                        "enabled": true,
                        "workspace_id": "w-00",
                        "target": { "kind": "unknown", "target_id": "x" }
                    }
                ]
            }
        }),
    )
    .await?;
    assert_eq!(bad_startup["ok"], false);
    assert_eq!(bad_startup["error"]["code"], "INVALID_ARGUMENT");

    let updated_workspace = request(
        &mut host,
        4,
        &host_token,
        "workspace.update",
        json!({
            "workspace_id": "w-00",
            "auto_start": [
                { "kind": "plugin", "target_id": "local.demo" },
                { "kind": "preset", "target_id": "p-00" }
            ]
        }),
    )
    .await?;
    assert_eq!(updated_workspace["ok"], true);
    assert_eq!(
        updated_workspace["result"]["workspace"]["preferences"]["auto_start"][0]["kind"],
        "plugin"
    );
    assert_eq!(
        updated_workspace["result"]["workspace"]["preferences"]["auto_start"][1]["target_id"],
        "p-00"
    );
    let list = request(&mut host, 5, &host_token, "workspace.list", json!({})).await?;
    assert_eq!(
        list["result"]["workspaces"][0]["preferences"]["auto_start"]
            .as_array()
            .map(|items| items.len()),
        Some(2)
    );
    Ok(())
}

// 覆盖：启动条目与随工作区主窗启动重复指向同一插件时，调度只注册一个运行实例。
#[tokio::test]
async fn startup_duplicate_plugin_targets_merge() -> anyhow::Result<()> {
    let env = TempEnv::create("startup-merge")?;
    env.disable_startup_plugins()?;
    env.add_plugin("alpha", "<!doctype html><html><body>alpha</body></html>")?;
    let meta_path = env.workspace.join(".cogx").join("workspace.json");
    fs::create_dir_all(env.workspace.join(".cogx"))?;
    fs::write(
        &meta_path,
        serde_json::to_vec_pretty(&json!({
            "preferences": {
                "auto_start": [
                    { "kind": "plugin", "target_id": "local.alpha" }
                ]
            }
        }))?,
    )?;
    env.write_settings(&json!({
        "startup": {
            "open_control_center": false,
            "entries": [
                {
                    "enabled": true,
                    "workspace_id": "w-00",
                    "target": { "kind": "plugin", "target_id": "local.alpha" }
                },
                { "enabled": true, "workspace_id": "w-00", "target": null }
            ]
        }
    }))?;
    let (server, _rx) = env.start_with_windows(5).await?;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;
    let instances = request(
        &mut host,
        1,
        &host_token,
        "plugin.instances.list",
        json!({ "workspace_id": "w-00", "page_size": 200 }),
    )
    .await?;
    assert_eq!(instances["ok"], true);
    let alpha_count = instances["result"]["instances"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|item| item["plugin_id"] == "local.alpha")
                .count()
        })
        .unwrap_or(0);
    assert_eq!(alpha_count, 1);
    Ok(())
}
