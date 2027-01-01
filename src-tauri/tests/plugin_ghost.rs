// 插件添加记录校对集成测试：打开插件列表时自动把源码缺失的非内置插件标为未添加。

mod common;

use anyhow::Context;
use common::TempEnv;
use common::connect_ws;
use common::request;
use serde_json::json;
use std::fs;

// 覆盖：源码缺失的已添加插件在 plugin.list 时自动标回未添加并保留记录与偏好，源码恢复后可重新添加。
#[tokio::test]
async fn list_reconciles_missing_plugin_source_and_keeps_record() -> anyhow::Result<()> {
    let env = TempEnv::create("plugin-ghost")?;
    env.disable_startup_plugins()?;
    let cogx_dir = env.workspace.join(".cogx");
    fs::create_dir_all(&cogx_dir)?;
    fs::write(
        cogx_dir.join("plugins.json"),
        r#"[{"source":"local","plugin_name":"ghost","added":true,"enabled":true,"auto_reload":true,"navbar":true}]"#,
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
    let plugins = listed["data"]["items"].as_array().context("plugins")?;
    assert!(plugins.is_empty());
    assert_eq!(listed["data"]["category_counts"]["added"], 0);

    let raw_entries = fs::read_to_string(cogx_dir.join("plugins.json"))?;
    let entries: Vec<serde_json::Value> = serde_json::from_str(&raw_entries)?;
    let ghost = entries
        .iter()
        .find(|item| item["plugin_name"] == "ghost")
        .context("ghost record should be kept")?;
    assert_eq!(ghost["added"], false);
    assert_eq!(ghost["enabled"], true);
    assert_eq!(ghost["auto_reload"], true);
    assert_eq!(ghost["navbar"], true);

    // 源码恢复后回到未安装/未添加列表，重新添加可恢复原记录并保留偏好。
    env.write_plugin_source(
        "ghost",
        "<!DOCTYPE html><html><head><title>Ghost</title><script id=\"cogx-meta\" type=\"application/json\">{}</script></head><body></body></html>",
    )?;
    let restored = request(
        &mut host,
        2,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let restored_items = restored["data"]["items"]
        .as_array()
        .context("restored plugins")?;
    let visible = restored_items
        .iter()
        .find(|item| item["plugin_id"] == "local.ghost")
        .context("restored plugin missing from list")?;
    assert_eq!(visible["installed"], true);
    assert_eq!(visible["record"]["added"], false);

    let added = request(
        &mut host,
        3,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.ghost", "added": true }),
    )
    .await?;
    assert_eq!(added["ok"], true);
    assert_eq!(added["data"]["record"]["added"], true);
    assert_eq!(added["data"]["record"]["auto_reload"], true);
    assert_eq!(added["data"]["record"]["navbar"], true);
    Ok(())
}
