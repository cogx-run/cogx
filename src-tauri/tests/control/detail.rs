use super::drain_window_requests;
use super::recv_window_request;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::request;
use cogx_core::contract::DetailKind;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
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
        "view.open_detail",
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
            assert_eq!(kind, DetailKind::Plugin);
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
        "view.open_detail",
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
            assert_eq!(kind, DetailKind::Preset);
            assert_eq!(target_id, "");
            assert_eq!(title, "test · 新建分屏预设");
        }
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    }

    let bad_kind = request(
        &mut host,
        3,
        &host_token,
        "view.open_detail",
        json!({ "workspace_id": "w-00", "kind": "unknown", "target_id": "x" }),
    )
    .await?;
    assert_eq!(bad_kind["ok"], false);
    assert_eq!(bad_kind["error"]["code"], "INVALID_ARGUMENT");

    let missing_target = request(
        &mut host,
        4,
        &host_token,
        "view.open_detail",
        json!({ "workspace_id": "w-00", "kind": "plugin", "target_id": "" }),
    )
    .await?;
    assert_eq!(missing_target["ok"], false);
    assert_eq!(missing_target["error"]["code"], "INVALID_ARGUMENT");
    Ok(())
}

// 覆盖：工作区关闭时关闭文件预览与详情窗口，并回收对应宿主窗口令牌。
#[tokio::test]
async fn workspace_close_closes_detail_and_file_windows() -> anyhow::Result<()> {
    let env = TempEnv::create("close-aux-windows")?;
    env.disable_startup_plugins()?;
    let (server, mut rx) = env.start_with_windows(5).await?;
    drain_window_requests(&mut rx);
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
    drain_window_requests(&mut rx);
    let workspace_id = WorkspaceId::parse("w-00")?;
    let token_workspace = workspace_id.clone();
    server.state.core.call_blocking(move |core| {
        core.ensure_host_window_token(
            "file-w-00-abc",
            WindowKind::FilePreview,
            Some(token_workspace.clone()),
            None,
        )?;
        core.ensure_host_window_token(
            "detail-w-00-plugin-abc",
            WindowKind::Detail,
            Some(token_workspace),
            None,
        )?;
        Ok::<(), anyhow::Error>(())
    })??;
    let closed = request(
        &mut host,
        2,
        &host_token,
        "workspace.delete",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(closed["ok"], true);
    let mut closed_labels: Vec<String> = Vec::new();
    let mut closed_workspace = false;
    for _ in 0..6 {
        match recv_window_request(&mut rx).await? {
            WindowRequest::CloseHostWindow { window_label } => closed_labels.push(window_label),
            WindowRequest::CloseWorkspace { workspace_id } => {
                closed_workspace = workspace_id.as_str() == "w-00";
            }
            _ => {}
        }
        if closed_workspace && closed_labels.len() == 2 {
            break;
        }
    }
    assert!(closed_workspace);
    assert!(closed_labels.contains(&"file-w-00-abc".to_string()));
    assert!(closed_labels.contains(&"detail-w-00-plugin-abc".to_string()));
    let remaining = server.state.core.call_blocking(|core| {
        (
            core.host_window_token("file-w-00-abc").is_some(),
            core.host_window_token("detail-w-00-plugin-abc").is_some(),
        )
    })?;
    assert_eq!(remaining, (false, false));
    Ok(())
}
