use super::recv_window_request;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::request;
use cogx_tauri::window::WindowRequest;
use serde_json::json;

// 覆盖：detail.open 校验类型与目标，拼出“工作区名 · 目标名”标题并发送详情窗口请求。
#[tokio::test]
async fn detail_open_sends_window_request() -> anyhow::Result<()> {
    let env = TempEnv::create("detail-open")?;
    env.disable_startup_plugins()?;
    let (server, mut rx) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let opened = request(
        &mut host,
        1,
        &host_token,
        "detail.open",
        json!({
            "workspace_id": "w-00",
            "kind": "plugin",
            "target_id": "local.demo",
            "title": "Demo"
        }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    match recv_window_request(&mut rx).await? {
        WindowRequest::OpenDetail {
            workspace_id,
            kind,
            target_id,
            title,
        } => {
            assert_eq!(workspace_id.as_str(), "w-00");
            assert_eq!(kind, "plugin");
            assert_eq!(target_id, "local.demo");
            assert_eq!(title, "test · Demo");
        }
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    }

    // 新建分屏预设允许空目标，标题仍由工作区名与传入名称拼接
    let created = request(
        &mut host,
        2,
        &host_token,
        "detail.open",
        json!({
            "workspace_id": "w-00",
            "kind": "preset",
            "target_id": "",
            "title": "新建分屏预设"
        }),
    )
    .await?;
    assert_eq!(created["ok"], true);
    match recv_window_request(&mut rx).await? {
        WindowRequest::OpenDetail {
            kind,
            target_id,
            title,
            ..
        } => {
            assert_eq!(kind, "preset");
            assert_eq!(target_id, "");
            assert_eq!(title, "test · 新建分屏预设");
        }
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    }

    let bad_kind = request(
        &mut host,
        3,
        &host_token,
        "detail.open",
        json!({ "workspace_id": "w-00", "kind": "unknown", "target_id": "x" }),
    )
    .await?;
    assert_eq!(bad_kind["ok"], false);
    assert_eq!(bad_kind["error"]["code"], "INVALID_ARGUMENT");

    let missing_target = request(
        &mut host,
        4,
        &host_token,
        "detail.open",
        json!({ "workspace_id": "w-00", "kind": "plugin", "target_id": "" }),
    )
    .await?;
    assert_eq!(missing_target["ok"], false);
    assert_eq!(missing_target["error"]["code"], "INVALID_ARGUMENT");
    Ok(())
}
