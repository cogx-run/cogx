// 宿主窗口令牌与作用域集成测试：覆盖工作区窗口、dialog 浮窗、上传端点与广播过滤。

mod common;
use anyhow::Context;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use cogx_tauri::window::WindowRequest;
use common::*;
use serde_json::json;
use std::fs;

// 覆盖：工作区窗口令牌只能访问本工作区 API，不能调用全局方法或跨工作区参数，吊销后令牌失效。
#[tokio::test]
async fn workspace_window_token_is_scoped_and_revoked() -> anyhow::Result<()> {
    let env = TempEnv::create("workspace-scope")?;
    env.set_open_on_startup(false)?;
    env.add_plugin("demo", PLUGIN_INDEX)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let control_host = format!("cogx.localhost:{port}");
    let control_token = env.host_token(port).await?;
    let mut control = connect_ws(port, &control_host).await?;
    // 登记第二个工作区，验证工作区窗口只看到自身工作区
    let second = env.root.join("second-workspace");
    fs::create_dir_all(&second)?;
    let registered = request(
        &mut control,
        1,
        &control_token,
        "workspace.register",
        json!({ "path": second.to_string_lossy(), "name": "second" }),
    )
    .await?;
    assert_eq!(registered["ok"], true);

    let workspace_id = WorkspaceId::parse("w-00")?;
    let token = server.state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id),
        None,
    )?;
    let workspace_host = format!("w-00.localhost:{port}");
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
    assert_eq!(workspaces.len(), 1);
    assert_eq!(workspaces[0]["workspace_id"], "w-00");

    // 跨工作区参数、全局方法与全局设置调用一律拒绝
    let cross = request(
        &mut workspace_ws,
        3,
        token.as_str(),
        "plugin.list",
        json!({ "workspace_id": "w-01" }),
    )
    .await?;
    assert_eq!(cross["error"]["code"], "PERMISSION_DENIED");
    let global = request(
        &mut workspace_ws,
        4,
        token.as_str(),
        "settings.get",
        json!({}),
    )
    .await?;
    assert_eq!(global["error"]["code"], "PERMISSION_DENIED");
    let register = request(
        &mut workspace_ws,
        5,
        token.as_str(),
        "workspace.register",
        json!({ "path": second.to_string_lossy() }),
    )
    .await?;
    assert_eq!(register["error"]["code"], "PERMISSION_DENIED");

    // 本工作区插件操作可用，且插件变化推送会到达同工作区连接
    let plugins = request(
        &mut workspace_ws,
        6,
        token.as_str(),
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(plugins["ok"], true);
    let favorite = request(
        &mut workspace_ws,
        7,
        token.as_str(),
        "plugin.set_favorite",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo", "favorited": true }),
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

    // 开发工具只能打开自身窗口
    let devtools_wrong = request(
        &mut workspace_ws,
        8,
        token.as_str(),
        "internal.open_devtools",
        json!({ "window_label": "control" }),
    )
    .await?;
    assert_eq!(devtools_wrong["error"]["code"], "PERMISSION_DENIED");
    let devtools_self = request(
        &mut workspace_ws,
        9,
        token.as_str(),
        "internal.open_devtools",
        json!({ "window_label": "workspace-w-00" }),
    )
    .await?;
    assert_eq!(devtools_self["ok"], true);
    let devtools_request = windows.recv().await.context("devtools request")?;
    assert_eq!(
        devtools_request,
        WindowRequest::OpenDevTools {
            window_label: "workspace-w-00".to_string(),
        }
    );

    // 吊销窗口令牌后同一连接上的后续请求全部拒绝
    assert!(server.state.revoke_host_window("workspace-w-00").is_some());
    let after_revoke = request(
        &mut workspace_ws,
        10,
        token.as_str(),
        "workspace.list",
        json!({}),
    )
    .await?;
    assert_eq!(after_revoke["error"]["code"], "PERMISSION_DENIED");
    Ok(())
}

// 覆盖：dialog 浮窗令牌只能应答自身 subject，不能调用工作区 API；上传端点拒绝 dialog 令牌。
#[tokio::test]
async fn dialog_tokens_are_scoped_and_cannot_upload() -> anyhow::Result<()> {
    let env = TempEnv::create("dialog-scope")?;
    env.set_open_on_startup(false)?;
    let (server, _windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let control_host = format!("cogx.localhost:{port}");
    let dialog_host = format!("dialog.cogx.localhost:{port}");
    let notify_token = server.state.ensure_host_window_token(
        "notify-n-9",
        WindowKind::DialogNotify,
        None,
        Some("n-9".to_string()),
    )?;
    let mut notify_ws = connect_ws(port, &dialog_host).await?;
    // 错误编号被拒，正确编号可用；工作区方法与跨窗口开发工具被拒
    let wrong = request(
        &mut notify_ws,
        1,
        notify_token.as_str(),
        "notify.dismiss",
        json!({ "notification_id": "n-8" }),
    )
    .await?;
    assert_eq!(wrong["error"]["code"], "PERMISSION_DENIED");
    let right = request(
        &mut notify_ws,
        2,
        notify_token.as_str(),
        "notify.dismiss",
        json!({ "notification_id": "n-9" }),
    )
    .await?;
    assert_eq!(right["ok"], true);
    let workspace_call = request(
        &mut notify_ws,
        3,
        notify_token.as_str(),
        "workspace.list",
        json!({}),
    )
    .await?;
    assert_eq!(workspace_call["error"]["code"], "PERMISSION_DENIED");
    let devtools_wrong = request(
        &mut notify_ws,
        4,
        notify_token.as_str(),
        "internal.open_devtools",
        json!({ "window_label": "control" }),
    )
    .await?;
    assert_eq!(devtools_wrong["error"]["code"], "PERMISSION_DENIED");

    let confirm_token = server.state.ensure_host_window_token(
        "confirm-n-3",
        WindowKind::DialogConfirm,
        None,
        Some("n-3".to_string()),
    )?;
    let mut confirm_ws = connect_ws(port, &dialog_host).await?;
    let wrong = request(
        &mut confirm_ws,
        1,
        confirm_token.as_str(),
        "confirm.respond",
        json!({ "request_id": "n-4", "confirmed": true }),
    )
    .await?;
    assert_eq!(wrong["error"]["code"], "PERMISSION_DENIED");
    let right = request(
        &mut confirm_ws,
        2,
        confirm_token.as_str(),
        "confirm.respond",
        json!({ "request_id": "n-3", "confirmed": false }),
    )
    .await?;
    assert_eq!(right["ok"], true);
    assert_eq!(right["result"]["resolved"], false);
    let cross = request(
        &mut confirm_ws,
        3,
        confirm_token.as_str(),
        "notify.dismiss",
        json!({ "notification_id": "n-3" }),
    )
    .await?;
    assert_eq!(cross["error"]["code"], "PERMISSION_DENIED");

    let fault_token = server.state.ensure_host_window_token(
        "fault-n-5",
        WindowKind::DialogFault,
        None,
        Some("n-5".to_string()),
    )?;
    let mut fault_ws = connect_ws(port, &dialog_host).await?;
    let wrong = request(
        &mut fault_ws,
        1,
        fault_token.as_str(),
        "fault.resolve",
        json!({ "fault_id": "n-6", "action": "restart" }),
    )
    .await?;
    assert_eq!(wrong["error"]["code"], "PERMISSION_DENIED");
    let missing = request(
        &mut fault_ws,
        2,
        fault_token.as_str(),
        "fault.resolve",
        json!({ "fault_id": "n-5", "action": "dismiss" }),
    )
    .await?;
    assert_eq!(missing["ok"], true);
    assert_eq!(missing["result"]["resolved"], false);
    let cross = request(
        &mut fault_ws,
        3,
        fault_token.as_str(),
        "notify.dismiss",
        json!({ "notification_id": "n-5" }),
    )
    .await?;
    assert_eq!(cross["error"]["code"], "PERMISSION_DENIED");

    // 上传端点：dialog 域直接 404，控制中心域带 dialog 令牌 401，工作区令牌允许
    let dialog_auth = format!("Bearer {}", notify_token.as_str());
    let response = http_request(
        port,
        "POST",
        Some(&dialog_host),
        "/__cogxapi/import/begin?name=dir",
        &[("Authorization", dialog_auth.as_str())],
    )
    .await?;
    assert_eq!(response.status, 404);
    let response = http_request(
        port,
        "POST",
        Some(&control_host),
        "/__cogxapi/import/begin?name=dir",
        &[("Authorization", dialog_auth.as_str())],
    )
    .await?;
    assert_eq!(response.status, 401);

    let workspace_id = WorkspaceId::parse("w-00")?;
    let workspace_token = server.state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id),
        None,
    )?;
    let workspace_host = format!("w-00.localhost:{port}");
    let workspace_auth = format!("Bearer {}", workspace_token.as_str());
    let response = http_request(
        port,
        "POST",
        Some(&workspace_host),
        "/__cogxapi/import/begin?name=dir",
        &[("Authorization", workspace_auth.as_str())],
    )
    .await?;
    assert_eq!(response.status, 200);
    Ok(())
}
