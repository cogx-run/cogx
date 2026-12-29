// 宿主窗口令牌与广播路由集成测试：覆盖工作区窗口、dialog 浮窗与上传端点。

mod common;
use anyhow::Context;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use cogx_tauri::window::WindowRequest;
use common::PLUGIN_INDEX;
use common::TempEnv;
use common::connect_ws;
use common::http_request;
use common::recv_json;
use common::request;
use serde_json::json;
use std::fs;

// 覆盖：宿主 UI 窗口权限等效，工作区窗口可调用全部 ui-api，令牌吊销后请求全部拒绝。
#[tokio::test]
async fn workspace_window_token_is_host_scoped_and_revoked() -> anyhow::Result<()> {
    let env = TempEnv::create("workspace-scope")?;
    env.set_open_on_startup(false)?;
    env.add_plugin("demo", PLUGIN_INDEX)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let control_host = format!("cogx.localhost:{port}");
    let control_token = env.host_token(port).await?;
    let mut control = connect_ws(port, &control_host).await?;
    // 登记第二个工作区，验证工作区窗口与其它宿主窗口看到同一份工作区列表
    let second = env.root.join("second-workspace");
    fs::create_dir_all(&second)?;
    let registered = request(
        &mut control,
        1,
        &control_token,
        "workspace.create",
        json!({ "path": second.to_string_lossy(), "name": "second" }),
    )
    .await?;
    assert_eq!(registered["ok"], true);

    let workspace_id = WorkspaceId::parse("w-00")?;
    let token_workspace = workspace_id.clone();
    let token = server.state.core.call_blocking(move |core| {
        core.ensure_host_window_token(
            "workspace-w-00",
            WindowKind::Workspace,
            Some(token_workspace),
            None,
        )
    })??;
    let workspace_host = format!("cogx.localhost:{port}");
    let mut workspace_ws = connect_ws(port, &workspace_host).await?;
    let mut observer = connect_ws(port, &workspace_host).await?;

    // 打开本工作区并列出工作区与插件；观察者先发一条请求登记宿主连接
    let opened = request(
        &mut workspace_ws,
        1,
        token.as_str(),
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    let open_request = windows
        .recv()
        .await
        .context("open workspace window request")?;
    assert!(matches!(open_request, WindowRequest::OpenWorkspace { .. }));
    let observer_list = request(
        &mut observer,
        100,
        token.as_str(),
        "workspace.list",
        json!({}),
    )
    .await?;
    assert_eq!(observer_list["ok"], true);
    let listed = request(
        &mut workspace_ws,
        2,
        token.as_str(),
        "workspace.list",
        json!({}),
    )
    .await?;
    let workspaces = listed["result"]["workspaces"]
        .as_array()
        .context("workspaces")?;
    assert_eq!(workspaces.len(), 2);

    // 宿主窗口权限等效：全局设置与其它工作区的查询同样可调用
    let settings = request(
        &mut workspace_ws,
        3,
        token.as_str(),
        "settings.get",
        json!({}),
    )
    .await?;
    assert_eq!(settings["ok"], true);
    let other_workspace = request(
        &mut workspace_ws,
        4,
        token.as_str(),
        "workspace.detail",
        json!({ "workspace_id": "w-01" }),
    )
    .await?;
    assert_eq!(other_workspace["ok"], true);

    // 插件变化推送只投递给对应工作区连接
    let plugins = request(
        &mut workspace_ws,
        5,
        token.as_str(),
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(plugins["ok"], true);
    let favorite = request(
        &mut workspace_ws,
        6,
        token.as_str(),
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo", "added": true }),
    )
    .await?;
    assert_eq!(favorite["ok"], true);
    let mut found_plugin_push = false;
    for _ in 0..4 {
        let push = recv_json(&mut observer).await?;
        if push["event"] == "plugins-changed" && push["data"]["workspace_id"] == "w-00" {
            found_plugin_push = true;
            break;
        }
    }
    assert!(found_plugin_push);

    // 开发工具可按任意窗口标签打开
    let devtools = request(
        &mut workspace_ws,
        7,
        token.as_str(),
        "window.devtools.open",
        json!({ "window_label": "control" }),
    )
    .await?;
    assert_eq!(devtools["ok"], true);
    let devtools_request = windows.recv().await.context("devtools request")?;
    assert_eq!(
        devtools_request,
        WindowRequest::OpenDevTools {
            window_label: "control".to_string(),
        }
    );

    // 省略窗口标签时打开调用方当前窗口
    let current_devtools = request(
        &mut workspace_ws,
        8,
        token.as_str(),
        "window.devtools.open",
        json!({}),
    )
    .await?;
    assert_eq!(current_devtools["ok"], true);
    let current_devtools_request = windows.recv().await.context("current devtools request")?;
    assert_eq!(
        current_devtools_request,
        WindowRequest::OpenDevTools {
            window_label: "workspace-w-00".to_string(),
        }
    );

    // 吊销窗口令牌后同一连接上的后续请求全部拒绝
    let revoked = server
        .state
        .core
        .call_blocking(|core| core.revoke_host_window("workspace-w-00"))?;
    assert!(revoked.is_some());
    let after_revoke = request(
        &mut workspace_ws,
        9,
        token.as_str(),
        "workspace.list",
        json!({}),
    )
    .await?;
    assert_eq!(after_revoke["error"]["code"], "PERMISSION_DENIED");
    Ok(())
}

// 覆盖：dialog 浮窗与其它宿主窗口权限等效，回调按编号处理；上传端点按宿主令牌统一放行。
#[tokio::test]
async fn dialog_tokens_share_host_permissions_and_upload_rule() -> anyhow::Result<()> {
    let env = TempEnv::create("dialog-scope")?;
    env.set_open_on_startup(false)?;
    let (server, _windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let control_host = format!("cogx.localhost:{port}");
    let dialog_host = format!("cogx.localhost:{port}");
    let notify_token = server.state.core.call_blocking(|core| {
        core.ensure_host_window_token(
            "notify-n-9",
            WindowKind::DialogNotify,
            None,
            Some("n-9".to_string()),
        )
    })??;
    let mut notify_ws = connect_ws(port, &dialog_host).await?;
    // 通知回调可处理任意编号；其它宿主方法同样可用
    let wrong = request(
        &mut notify_ws,
        1,
        notify_token.as_str(),
        "dialog.resolve",
        json!({ "kind": "notify", "notification_id": "n-8", "action": "dismiss" }),
    )
    .await?;
    assert_eq!(wrong["ok"], true);
    let workspace_call = request(
        &mut notify_ws,
        2,
        notify_token.as_str(),
        "workspace.list",
        json!({}),
    )
    .await?;
    assert_eq!(workspace_call["ok"], true);
    let devtools = request(
        &mut notify_ws,
        3,
        notify_token.as_str(),
        "window.devtools.open",
        json!({ "window_label": "control" }),
    )
    .await?;
    assert_eq!(devtools["ok"], true);

    let confirm_token = server.state.core.call_blocking(|core| {
        core.ensure_host_window_token(
            "confirm-n-3",
            WindowKind::DialogConfirm,
            None,
            Some("n-3".to_string()),
        )
    })??;
    let mut confirm_ws = connect_ws(port, &dialog_host).await?;
    let wrong = request(
        &mut confirm_ws,
        1,
        confirm_token.as_str(),
        "dialog.resolve",
        json!({ "kind": "confirm", "request_id": "n-4", "confirmed": true }),
    )
    .await?;
    assert_eq!(wrong["ok"], true);
    assert_eq!(wrong["result"]["resolved"], false);
    let right = request(
        &mut confirm_ws,
        2,
        confirm_token.as_str(),
        "dialog.resolve",
        json!({ "kind": "confirm", "request_id": "n-3", "confirmed": false }),
    )
    .await?;
    assert_eq!(right["ok"], true);
    assert_eq!(right["result"]["resolved"], false);

    let fault_token = server.state.core.call_blocking(|core| {
        core.ensure_host_window_token(
            "fault-n-5",
            WindowKind::DialogFault,
            None,
            Some("n-5".to_string()),
        )
    })??;
    let mut fault_ws = connect_ws(port, &dialog_host).await?;
    let missing = request(
        &mut fault_ws,
        1,
        fault_token.as_str(),
        "dialog.resolve",
        json!({ "kind": "fault", "fault_id": "n-5", "action": "dismiss" }),
    )
    .await?;
    assert_eq!(missing["ok"], true);
    assert_eq!(missing["result"]["resolved"], false);

    // 上传端点：统一要求宿主域与有效宿主窗口令牌，dialog 与工作区令牌都放行
    let dialog_auth = format!("Bearer {}", notify_token.as_str());
    let response = http_request(
        port,
        "POST",
        Some(&control_host),
        "/__plugin_api/import/begin?name=dir",
        &[("Authorization", dialog_auth.as_str())],
    )
    .await?;
    assert_eq!(response.status, 200);

    let workspace_id = WorkspaceId::parse("w-00")?;
    let workspace_token = server.state.core.call_blocking(move |core| {
        core.ensure_host_window_token(
            "workspace-w-00",
            WindowKind::Workspace,
            Some(workspace_id),
            None,
        )
    })??;
    let workspace_host = format!("cogx.localhost:{port}");
    let workspace_auth = format!("Bearer {}", workspace_token.as_str());
    let response = http_request(
        port,
        "POST",
        Some(&workspace_host),
        "/__plugin_api/import/begin?name=dir",
        &[("Authorization", workspace_auth.as_str())],
    )
    .await?;
    assert_eq!(response.status, 200);
    Ok(())
}
