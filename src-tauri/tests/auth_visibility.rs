// 授权申请、授权窗宿主方法与可见性事件集成测试。

mod common;

use anyhow::Context;
use cogx_core::contract::FrameKind;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use cogx_tauri::window::WindowRequest;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::recv_wire;
use common::request;
use common::send_request;
use serde_json::Value;
use serde_json::json;
use std::time::Duration;

// 收集指定请求响应之前的全部推送帧与响应头。
async fn collect_until_response(
    ws: &mut common::WsStream,
    id: u64,
) -> anyhow::Result<(Vec<(String, Value)>, Value)> {
    let mut pushes: Vec<(String, Value)> = Vec::new();
    loop {
        let (kind, header, _payload) = recv_wire(ws).await?;
        if kind == FrameKind::Push {
            let event = header["event"].as_str().unwrap_or("").to_string();
            pushes.push((event, header));
            continue;
        }
        if header.get("id").and_then(Value::as_u64) == Some(id) {
            return Ok((pushes, header));
        }
    }
}

// 覆盖：visible 翻转时向该页面连接推送 visibility-change（sender=CogX），未变化不重复推送。
#[tokio::test]
async fn visibility_transitions_push_reserved_event() -> anyhow::Result<()> {
    let env = TempEnv::create("visibility")?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let server = env.start().await?;
    let port = server.port;
    let host = format!("cogx.localhost:{port}");
    let plugin_token = fetch_plugin_token(port, "alpha").await?;
    let mut plugin = connect_ws(port, &host).await?;

    send_request(
        &mut plugin,
        1,
        &plugin_token,
        "internal.ready",
        json!({ "top": true, "visible": true }),
    )
    .await?;
    let (_, ready) = collect_until_response(&mut plugin, 1).await?;
    assert_eq!(ready["ok"], true);

    send_request(
        &mut plugin,
        2,
        &plugin_token,
        "internal.page_state",
        json!({ "visible": false }),
    )
    .await?;
    let (pushes, response) = collect_until_response(&mut plugin, 2).await?;
    assert_eq!(response["ok"], true);
    let hidden = pushes
        .iter()
        .find(|(event, _)| event == "visibility-change")
        .context("missing visibility push")?;
    assert_eq!(hidden.1["sender"], "CogX");
    assert_eq!(hidden.1["data"]["visible"], false);

    // 同值重复上报不产生新事件
    send_request(
        &mut plugin,
        3,
        &plugin_token,
        "internal.page_state",
        json!({ "visible": false }),
    )
    .await?;
    let (unchanged, _) = collect_until_response(&mut plugin, 3).await?;
    assert!(
        !unchanged
            .iter()
            .any(|(event, _)| event == "visibility-change")
    );

    send_request(
        &mut plugin,
        4,
        &plugin_token,
        "internal.page_state",
        json!({ "visible": true }),
    )
    .await?;
    let (shown, _) = collect_until_response(&mut plugin, 4).await?;
    let visible = shown
        .iter()
        .find(|(event, _)| event == "visibility-change")
        .context("missing visibility push")?;
    assert_eq!(visible.1["data"]["visible"], true);
    Ok(())
}

// 覆盖：requestAuth 弹出授权窗且 2 秒内不重复；授权窗可定位控制中心并关闭；授权变更推 instance-change。
#[tokio::test]
async fn request_auth_dialog_routes_through_message_bus_and_auth_change_pushes()
-> anyhow::Result<()> {
    let env = TempEnv::create("auth-flow")?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    while windows.try_recv().is_ok() {}

    let host_host = format!("cogx.localhost:{port}");
    let plugin_token = fetch_plugin_token(port, "alpha").await?;
    let mut plugin = connect_ws(port, &host_host).await?;

    // 绑上页面连接并触发一次授权申请
    let subscribed = request(
        &mut plugin,
        1,
        &plugin_token,
        "events.on",
        json!({ "id": 1, "callback_id": 1, "events": ["instance-change"] }),
    )
    .await?;
    assert_eq!(subscribed["ok"], true);
    let requested = request(&mut plugin, 2, &plugin_token, "request_auth", json!({})).await?;
    assert_eq!(requested["ok"], true);
    let prompt = windows.recv().await.context("auth prompt request")?;
    match prompt {
        WindowRequest::OpenAuthPrompt {
            workspace_id,
            plugin_id,
        } => {
            assert_eq!(workspace_id.as_str(), "w-00");
            assert_eq!(plugin_id.as_str(), "local.alpha");
        }
        other => anyhow::bail!("unexpected window request: {other:?}"),
    }
    // 2 秒内再次调用返回成功但不重复弹窗
    let throttled = request(&mut plugin, 3, &plugin_token, "request_auth", json!({})).await?;
    assert_eq!(throttled["ok"], true);
    tokio::time::sleep(Duration::from_millis(30)).await;
    while let Ok(extra) = windows.try_recv() {
        assert!(
            !matches!(extra, WindowRequest::OpenAuthPrompt { .. }),
            "duplicate auth prompt should be throttled: {extra:?}"
        );
    }

    // 授权提示窗与其它宿主窗口权限等效：可调用宿主方法，也可定位任意插件授权页
    let auth_label = "auth-w-00-local-alpha";
    let auth_workspace = WorkspaceId::parse("w-00")?;
    let auth_token = server.state.core.call_blocking(move |core| {
        core.ensure_host_window_token(
            auth_label,
            WindowKind::DialogAuth,
            Some(auth_workspace),
            Some("local.alpha".to_string()),
        )
    })??;
    let mut auth_ws = connect_ws(port, &host_host).await?;
    let allowed_target = request(
        &mut auth_ws,
        1,
        auth_token.as_str(),
        "dialog.resolve",
        json!({ "kind": "auth_open_center", "workspace_id": "w-00", "plugin_id": "local.alpha" }),
    )
    .await?;
    assert_eq!(allowed_target["ok"], true);
    let listed_by_auth = request(
        &mut auth_ws,
        2,
        auth_token.as_str(),
        "workspace.list",
        json!({}),
    )
    .await?;
    assert_eq!(listed_by_auth["ok"], true);

    // 控制中心先登记连接，以便接住 settings-open 消息
    let control_token = env.host_token(port).await?;
    let mut control = connect_ws(port, &host_host).await?;
    let listed = request(&mut control, 1, &control_token, "workspace.list", json!({})).await?;
    assert_eq!(listed["ok"], true);
    while windows.try_recv().is_ok() {}

    let opened = request(
        &mut auth_ws,
        3,
        auth_token.as_str(),
        "dialog.resolve",
        json!({ "kind": "auth_open_center", "workspace_id": "w-00", "plugin_id": "local.alpha" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    let open_center = windows.recv().await.context("open control settings")?;
    assert!(matches!(open_center, WindowRequest::OpenControl));
    let close_dialog = windows.recv().await.context("close auth dialog")?;
    assert_eq!(
        close_dialog,
        WindowRequest::CloseAuthDialog {
            window_label: auth_label.to_string(),
        }
    );
    let mut settings_push = false;
    for _ in 0..6 {
        let (kind, header, _) = recv_wire(&mut control).await?;
        if kind == FrameKind::Push
            && header["event"] == "view.settings_requested"
            && header["data"]["workspace_id"] == "w-00"
            && header["data"]["plugin_id"] == "local.alpha"
            && header["data"]["panel"] == "permissions"
        {
            assert_eq!(header["sender"], "CogX");
            settings_push = true;
            break;
        }
    }
    assert!(settings_push, "settings-open push missing");

    let dismissed = request(
        &mut auth_ws,
        4,
        auth_token.as_str(),
        "dialog.resolve",
        json!({ "kind": "auth_dismiss" }),
    )
    .await?;
    assert_eq!(dismissed["ok"], true);
    let close_again = windows
        .recv()
        .await
        .context("close auth dialog from dismiss")?;
    assert_eq!(
        close_again,
        WindowRequest::CloseAuthDialog {
            window_label: auth_label.to_string(),
        }
    );

    // 授权变更：运行中插件收到 instance-change 且 auth 快照同步更新
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;
    let granted = request(
        &mut host,
        1,
        &host_token,
        "permission.save",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "record": { "network": ["api.example.com:443"] } }),
    )
    .await?;
    assert_eq!(granted["ok"], true);
    let mut auth_push = None;
    for _ in 0..6 {
        let (kind, header, _) = recv_wire(&mut plugin).await?;
        if kind == FrameKind::Push && header["event"] == "instance-change" {
            auth_push = Some(header);
            break;
        }
    }
    let auth_push = auth_push.context("instance-change push missing")?;
    assert_eq!(auth_push["sender"], "CogX");
    assert_eq!(auth_push["data"]["changes"], json!(["auth"]));
    assert_eq!(
        auth_push["data"]["auth"]["network"],
        json!(["api.example.com:443"])
    );
    assert_eq!(auth_push["data"]["auth"]["csp"]["static"], false);
    Ok(())
}
