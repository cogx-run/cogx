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

// 覆盖：恢复上次工作区与直接打开控制中心两种偏好决定启动打开行为。
#[tokio::test]
async fn startup_preferences_decide_startup_windows() -> anyhow::Result<()> {
    // 场景一：默认恢复上次工作区（即使未勾选“随 CogX 启动”也会唤醒最后使用的工作区）
    let restore_env = TempEnv::create("startup-restore")?;
    restore_env.set_startup_record(false, Some(1_000))?;
    let (restore_server, mut restore_rx) = restore_env.start_with_windows(5).await?;
    let first = recv_window_request(&mut restore_rx).await?;
    match first {
        WindowRequest::OpenWorkspace { workspace_id, .. } => {
            assert_eq!(workspace_id.as_str(), "w-00");
        }
        other => return Err(anyhow::anyhow!("unexpected startup request: {other:?}")),
    }
    assert!(
        !restore_server
            .state
            .core
            .call_blocking(|core| core.should_open_startup_control())?
    );
    let workspaces = restore_server
        .state
        .core
        .call_blocking(|core| core.list_workspaces())??;
    assert_eq!(workspaces.len(), 1);
    assert!(workspaces[0].open);

    // 场景二：直接打开控制中心且未勾选“随 CogX 启动”，不打开任何工作区
    let control_env = TempEnv::create("startup-control")?;
    control_env.set_startup_record(false, Some(1_000))?;
    control_env.write_settings(&json!({
        "startup_mode": "open_control_center"
    }))?;
    let (control_server, mut control_rx) = control_env.start_with_windows(5).await?;
    assert!(
        control_server
            .state
            .core
            .call_blocking(|core| core.should_open_startup_control())?
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(control_rx.try_recv().is_err());
    let control_workspaces = control_server
        .state
        .core
        .call_blocking(|core| core.list_workspaces())??;
    assert_eq!(control_workspaces.len(), 1);
    assert!(!control_workspaces[0].open);

    // 场景三：直接打开控制中心并勾选“随 CogX 启动”，仍按登记顺序打开对应工作区
    let batch_env = TempEnv::create("startup-batch")?;
    batch_env.set_startup_record(true, None)?;
    batch_env.write_settings(&json!({
        "startup_mode": "open_control_center"
    }))?;
    let (batch_server, mut batch_rx) = batch_env.start_with_windows(5).await?;
    assert!(
        batch_server
            .state
            .core
            .call_blocking(|core| core.should_open_startup_control())?
    );
    let batch_first = recv_window_request(&mut batch_rx).await?;
    assert!(matches!(batch_first, WindowRequest::OpenWorkspace { .. }));
    Ok(())
}

// 覆盖：全局设置读写接口与工作区“随 CogX 启动”开关。
#[tokio::test]
async fn settings_and_workspace_startup_toggle_api() -> anyhow::Result<()> {
    let env = TempEnv::create("settings-api")?;
    env.set_open_on_startup(false)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let initial = request(&mut host, 1, &host_token, "settings.get", json!({})).await?;
    assert_eq!(initial["ok"], true);
    assert_eq!(
        initial["result"]["settings"]["startup_mode"],
        "restore_last_workspace"
    );

    let updated = request(
        &mut host,
        2,
        &host_token,
        "settings.update",
        json!({ "startup_mode": "open_control_center" }),
    )
    .await?;
    assert_eq!(updated["ok"], true);
    assert_eq!(
        updated["result"]["settings"]["startup_mode"],
        "open_control_center"
    );
    let saved: Value = serde_json::from_str(&fs::read_to_string(env.settings_path())?)?;
    assert_eq!(saved["startup_mode"], "open_control_center");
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

    let bad_mode = request(
        &mut host,
        3,
        &host_token,
        "settings.update",
        json!({ "startup_mode": "unknown" }),
    )
    .await?;
    assert_eq!(bad_mode["ok"], false);
    assert_eq!(bad_mode["error"]["code"], "INVALID_ARGUMENT");

    let toggled = request(
        &mut host,
        4,
        &host_token,
        "workspace.update",
        json!({ "workspace_id": "w-00", "open_on_startup": true }),
    )
    .await?;
    assert_eq!(toggled["ok"], true);
    assert_eq!(toggled["result"]["workspace"]["open_on_startup"], true);
    let list = request(&mut host, 5, &host_token, "workspace.list", json!({})).await?;
    assert_eq!(list["result"]["workspaces"][0]["open_on_startup"], true);
    Ok(())
}
