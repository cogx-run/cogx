// 宿主 API 集成测试：覆盖工作区登记/打开、插件发现、收藏启用与实例生命周期。

mod common;
use anyhow::Context;
use cogx_tauri::window::WindowRequest;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::http_request;
use common::recv_json;
use common::request;
use serde_json::json;
use std::fs;

// 覆盖：未收藏插件不可打开；收藏、启用后可打开并读写存储，关闭重开数据仍在。
#[tokio::test]
async fn host_api_controls_plugin_lifecycle_and_persists_storage() -> anyhow::Result<()> {
    let env = TempEnv::create("host-flow")?;
    env.set_open_on_startup(false)?;
    let plugin_html = "<!DOCTYPE html><html><head><title>Demo</title><script id=\"cogx-meta\" type=\"application/json\">{\"title\":\"Demo\",\"version\":\"1.2.3\"}</script></head><body>demo</body></html>";
    env.write_plugin_source("demo", plugin_html)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;
    let mut observer = connect_ws(port, &host_host).await?;
    let observer_list =
        request(&mut observer, 100, &host_token, "workspace.list", json!({})).await?;
    assert_eq!(observer_list["ok"], true);

    let listed = request(&mut host, 1, &host_token, "workspace.list", json!({})).await?;
    assert_eq!(listed["ok"], true);
    let workspaces = listed["result"]["workspaces"]
        .as_array()
        .context("workspaces")?;
    assert_eq!(workspaces.len(), 1);
    assert_eq!(workspaces[0]["workspace_id"], "w-00");
    assert_eq!(workspaces[0]["open"], false);

    let opened = request(
        &mut host,
        2,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    assert_eq!(opened["result"]["workspace"]["open"], true);
    let window_request = windows.recv().await.context("open window request")?;
    assert_eq!(
        window_request,
        WindowRequest::OpenWorkspace {
            workspace_id: cogx_core::contract::WorkspaceId::parse("w-00")?,
            name: "test".to_string(),
        }
    );

    let plugins = request(
        &mut host,
        3,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let plugin = &plugins["result"]["plugins"][0];
    assert_eq!(plugin["plugin_id"], "local.demo");
    assert_eq!(plugin["title"], "Demo");
    assert_eq!(plugin["version"], "1.2.3");
    assert_eq!(plugin["installed"], true);
    assert_eq!(plugin["favorited"], false);
    assert_eq!(plugin["enabled"], false);
    assert_eq!(plugin["running"], false);
    assert_eq!(plugin["domain"], "demo.local.w-00.localhost");

    // 未收藏不可打开，错误载荷不带跳转地址
    let rejected = request(
        &mut host,
        4,
        &host_token,
        "plugin.open",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo" }),
    )
    .await?;
    assert_eq!(rejected["ok"], false);
    assert_eq!(rejected["error"]["code"], "NOT_SUPPORTED");
    assert!(rejected["error"].get("action_url").is_none());
    // 唤醒失败时弹宿主通知窗说明原因
    let wake_failure = windows.recv().await.context("wake failure notification")?;
    match wake_failure {
        WindowRequest::OpenNotification {
            title,
            body,
            host_kind,
            ..
        } => {
            assert!(title.is_empty());
            assert_eq!(host_kind.as_deref(), Some("plugin_wake_failed"));
            assert!(body.contains("not favorited"));
        }
        other => anyhow::bail!("unexpected window request: {other:?}"),
    }

    // 收藏触发宿主推送
    let favorited = request(
        &mut host,
        5,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo", "patch": { "favorited": true } }),
    )
    .await?;
    assert_eq!(favorited["ok"], true);
    assert_eq!(favorited["result"]["plugin"]["favorited"], true);
    assert_eq!(favorited["result"]["plugin"]["enabled"], false);
    // 打开工作区已产生过推送，跳过它们直到本次收藏触发的插件变化推送
    let mut found_plugin_push = false;
    for _ in 0..4 {
        let push = recv_json(&mut observer).await?;
        if push["event"] == "plugins-changed" {
            assert_eq!(push["sender"], "CogX");
            assert_eq!(push["data"]["workspace_id"], "w-00");
            found_plugin_push = true;
            break;
        }
    }
    assert!(found_plugin_push);

    let enabled = request(
        &mut host,
        6,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo", "patch": { "enabled": true } }),
    )
    .await?;
    assert_eq!(enabled["ok"], true);
    assert_eq!(enabled["result"]["plugin"]["enabled"], true);

    let opened_plugin = request(
        &mut host,
        7,
        &host_token,
        "plugin.open",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo" }),
    )
    .await?;
    assert_eq!(opened_plugin["ok"], true);
    assert_eq!(opened_plugin["result"]["plugin"]["running"], true);
    assert_eq!(opened_plugin["result"]["plugin"]["state"], "loading");

    let plugin_token = fetch_plugin_token(port, "demo").await?;
    let mut plugin_ws = connect_ws(port, &host_host).await?;
    let ready = request(
        &mut plugin_ws,
        1,
        &plugin_token,
        "internal.ready",
        json!({}),
    )
    .await?;
    assert_eq!(ready["ok"], true);
    let write = request(
        &mut plugin_ws,
        2,
        &plugin_token,
        "storage.write",
        json!({ "path": "count", "content": "42" }),
    )
    .await?;
    assert_eq!(write["ok"], true);
    let read = request(
        &mut plugin_ws,
        3,
        &plugin_token,
        "storage.read",
        json!({ "path": "count" }),
    )
    .await?;
    assert_eq!(read["result"]["content"], "42");

    // 关闭实例后页面不可访问，重新打开拿到新实例且数据仍在
    let closed = request(
        &mut host,
        8,
        &host_token,
        "plugin.close",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo" }),
    )
    .await?;
    assert_eq!(closed["result"]["plugin"]["running"], false);
    let plugin_host = format!("demo.local.w-00.localhost:{port}");
    let gone = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(gone.status, 404);

    let reopened = request(
        &mut host,
        9,
        &host_token,
        "plugin.open",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo" }),
    )
    .await?;
    assert_eq!(reopened["result"]["plugin"]["running"], true);
    let second_token = fetch_plugin_token(port, "demo").await?;
    assert_ne!(second_token, plugin_token);
    let mut second_ws = connect_ws(port, &host_host).await?;
    let ready = request(
        &mut second_ws,
        1,
        &second_token,
        "internal.ready",
        json!({}),
    )
    .await?;
    assert_eq!(ready["ok"], true);
    let read = request(
        &mut second_ws,
        2,
        &second_token,
        "storage.read",
        json!({ "path": "count" }),
    )
    .await?;
    assert_eq!(read["result"]["content"], "42");

    // 禁用会结束实例并持久化插件状态
    let disabled = request(
        &mut host,
        10,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo", "patch": { "enabled": false } }),
    )
    .await?;
    assert_eq!(disabled["result"]["plugin"]["enabled"], false);
    assert_eq!(disabled["result"]["plugin"]["running"], false);
    let raw_entries = fs::read_to_string(env.workspace.join(".cogx").join("plugins.json"))?;
    let entries: Vec<serde_json::Value> = serde_json::from_str(&raw_entries)?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["plugin_name"], "demo");
    assert_eq!(entries[0]["enabled"], false);

    let closed_workspace = request(
        &mut host,
        11,
        &host_token,
        "workspace.close",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(closed_workspace["result"]["workspace"]["open"], false);
    let window_request = windows.recv().await.context("close window request")?;
    assert_eq!(
        window_request,
        WindowRequest::CloseWorkspace {
            workspace_id: cogx_core::contract::WorkspaceId::parse("w-00")?,
        }
    );
    Ok(())
}

// 覆盖：登记新工作区后可以打开并列出插件；重复路径登记返回参数错误。
#[tokio::test]
async fn host_api_registers_and_opens_workspace() -> anyhow::Result<()> {
    let env = TempEnv::create("host-register")?;
    env.set_open_on_startup(false)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let new_workspace = env.root.join("second-workspace");
    fs::create_dir_all(&new_workspace)?;
    let registered = request(
        &mut host,
        1,
        &host_token,
        "workspace.register",
        json!({ "path": new_workspace.to_string_lossy(), "name": "工作区二" }),
    )
    .await?;
    assert_eq!(registered["ok"], true);
    let record = &registered["result"]["workspace"];
    assert_eq!(record["workspace_id"], "w-01");
    assert_eq!(record["name"], "工作区二");
    assert_eq!(record["open"], false);
    assert!(new_workspace.join(".cogx").is_dir());

    let duplicate = request(
        &mut host,
        2,
        &host_token,
        "workspace.register",
        json!({ "path": new_workspace.to_string_lossy() }),
    )
    .await?;
    assert_eq!(duplicate["ok"], false);
    assert_eq!(duplicate["error"]["code"], "INVALID_ARGUMENT");

    let opened = request(
        &mut host,
        3,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-01" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    assert_eq!(opened["result"]["workspace"]["open"], true);
    let window_request = windows.recv().await.context("open window request")?;
    match window_request {
        WindowRequest::OpenWorkspace { workspace_id, name } => {
            assert_eq!(workspace_id.as_str(), "w-01");
            assert_eq!(name, "工作区二");
        }
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    }
    let plugins = request(
        &mut host,
        4,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-01" }),
    )
    .await?;
    assert_eq!(plugins["result"]["plugins"], json!([]));
    Ok(())
}

// 覆盖：服务重启后收藏/启用状态与插件存储数据仍在。
#[tokio::test]
async fn host_api_restores_plugin_state_and_storage_after_restart() -> anyhow::Result<()> {
    let env = TempEnv::create("host-restart")?;
    env.set_open_on_startup(false)?;
    let plugin_html =
        "<!DOCTYPE html><html><head><title>Persist</title></head><body>persist</body></html>";
    env.write_plugin_source("persist", plugin_html)?;
    let (first_server, _first_windows) = env.start_with_windows(5).await?;
    let first_port = first_server.port;
    let host_host = format!("cogx.localhost:{first_port}");
    let first_host_token = env.host_token(first_port).await?;
    let mut first_host = connect_ws(first_port, &host_host).await?;
    let opened = request(
        &mut first_host,
        1,
        &first_host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    let favorited = request(
        &mut first_host,
        2,
        &first_host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.persist", "patch": { "favorited": true } }),
    )
    .await?;
    assert_eq!(favorited["ok"], true);
    let enabled = request(
        &mut first_host,
        3,
        &first_host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.persist", "patch": { "enabled": true } }),
    )
    .await?;
    assert_eq!(enabled["ok"], true);
    let plugin_opened = request(
        &mut first_host,
        4,
        &first_host_token,
        "plugin.open",
        json!({ "workspace_id": "w-00", "plugin_id": "local.persist" }),
    )
    .await?;
    assert_eq!(plugin_opened["ok"], true);
    let first_token = fetch_plugin_token(first_port, "persist").await?;
    let mut first_plugin_ws = connect_ws(first_port, &host_host).await?;
    let ready = request(
        &mut first_plugin_ws,
        1,
        &first_token,
        "internal.ready",
        json!({}),
    )
    .await?;
    assert_eq!(ready["ok"], true);
    let write = request(
        &mut first_plugin_ws,
        2,
        &first_token,
        "storage.write",
        json!({ "path": "data", "content": "kept" }),
    )
    .await?;
    assert_eq!(write["ok"], true);
    drop(first_plugin_ws);
    drop(first_host);
    drop(first_server);

    // 第二次启动：重新走工作区打开、插件打开，确认状态与数据都回来了
    let (second_server, _second_windows) = env.start_with_windows(5).await?;
    let second_port = second_server.port;
    let second_host_host = format!("cogx.localhost:{second_port}");
    let second_host_token = env.host_token(second_port).await?;
    let mut second_host = connect_ws(second_port, &second_host_host).await?;
    let opened = request(
        &mut second_host,
        1,
        &second_host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    let listed = request(
        &mut second_host,
        2,
        &second_host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let plugin = &listed["result"]["plugins"][0];
    assert_eq!(plugin["plugin_id"], "local.persist");
    assert_eq!(plugin["favorited"], true);
    assert_eq!(plugin["enabled"], true);
    let plugin_opened = request(
        &mut second_host,
        3,
        &second_host_token,
        "plugin.open",
        json!({ "workspace_id": "w-00", "plugin_id": "local.persist" }),
    )
    .await?;
    assert_eq!(plugin_opened["ok"], true);
    let second_token = fetch_plugin_token(second_port, "persist").await?;
    let mut second_plugin_ws = connect_ws(second_port, &second_host_host).await?;
    let ready = request(
        &mut second_plugin_ws,
        1,
        &second_token,
        "internal.ready",
        json!({}),
    )
    .await?;
    assert_eq!(ready["ok"], true);
    let read = request(
        &mut second_plugin_ws,
        2,
        &second_token,
        "storage.read",
        json!({ "path": "data" }),
    )
    .await?;
    assert_eq!(read["result"]["content"], "kept");
    Ok(())
}
