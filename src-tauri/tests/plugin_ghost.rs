// 插件添加记录清理集成测试：覆盖本机已无源码的已添加插件仍可取消工作区添加。

mod common;

use anyhow::Context;
use common::TempEnv;
use common::connect_ws;
use common::request;
use serde_json::json;
use std::fs;

// 覆盖：添加记录残留但本机源码缺失的插件可以取消工作区添加，响应正常且列表与清单同步清理。
#[tokio::test]
async fn unfavorite_ghost_plugin_without_local_code_succeeds() -> anyhow::Result<()> {
    let env = TempEnv::create("plugin-ghost")?;
    env.set_open_on_startup(false)?;
    let cogx_dir = env.workspace.join(".cogx");
    fs::create_dir_all(&cogx_dir)?;
    fs::write(
        cogx_dir.join("plugins.json"),
        r#"[{"source":"local","plugin_name":"ghost","added":true,"enabled":true}]"#,
    )?;
    let (server, _windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let listed = request(
        &mut host,
        1,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(listed["ok"], true);
    let plugins = listed["result"]["plugins"].as_array().context("plugins")?;
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0]["plugin_id"], "local.ghost");
    assert_eq!(plugins[0]["installed"], false);

    let cleared = request(
        &mut host,
        2,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.ghost", "added": false }),
    )
    .await?;
    assert_eq!(cleared["ok"], true);
    assert_eq!(cleared["result"]["plugin"]["plugin_id"], "local.ghost");
    assert_eq!(cleared["result"]["plugin"]["installed"], false);
    assert_eq!(cleared["result"]["plugin"]["record"], json!(null));

    let after = request(
        &mut host,
        3,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(after["ok"], true);
    let remaining = after["result"]["plugins"]
        .as_array()
        .context("remaining plugins")?;
    assert!(remaining.is_empty());

    let raw_entries = fs::read_to_string(cogx_dir.join("plugins.json"))?;
    let entries: Vec<serde_json::Value> = serde_json::from_str(&raw_entries)?;
    assert!(entries.is_empty());
    Ok(())
}
