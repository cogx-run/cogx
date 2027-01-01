// 插件添加记录分类集成测试：源码缺失的已添加插件保留记录并归入 missing 分类。

mod common;

use anyhow::Context;
use common::TempEnv;
use common::connect_ws;
use common::request;
use serde_json::json;
use std::fs;

// 覆盖：源码缺失的已添加插件保留 added 状态并归入「已添加但无源码」分类，源码恢复后自动回到已添加。
#[tokio::test]
async fn missing_source_plugin_stays_added_and_recovers_when_source_returns() -> anyhow::Result<()>
{
    let env = TempEnv::create("plugin-ghost-recover")?;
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
    let ghost = plugins
        .iter()
        .find(|item| item["plugin_id"] == "local.ghost")
        .context("missing plugin should stay listed")?;
    assert_eq!(ghost["installed"], false);
    assert_eq!(ghost["record"]["added"], true);
    assert_eq!(listed["data"]["category_counts"]["missing"], 1);
    assert_eq!(listed["data"]["category_counts"]["added"], 0);

    let missing = request(
        &mut host,
        2,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00", "category": "missing" }),
    )
    .await?;
    assert_eq!(
        missing["data"]["items"].as_array().map(|items| items.len()),
        Some(1)
    );

    let raw_entries = fs::read_to_string(cogx_dir.join("plugins.json"))?;
    let entries: Vec<serde_json::Value> = serde_json::from_str(&raw_entries)?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["added"], true);
    assert_eq!(entries[0]["auto_reload"], true);

    // 源码恢复后自动回到已添加状态，无需重新添加。
    env.write_plugin_source(
        "ghost",
        "<!DOCTYPE html><html><head><title>Ghost</title><script id=\"cogx-meta\" type=\"application/json\">{}</script></head><body></body></html>",
    )?;
    let restored = request(
        &mut host,
        3,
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
    assert_eq!(visible["record"]["added"], true);
    assert_eq!(restored["data"]["category_counts"]["missing"], 0);
    Ok(())
}

// 覆盖：无源码的已添加插件仍可取消工作区添加，记录与分类计数同步清理。
#[tokio::test]
async fn missing_source_plugin_can_be_removed_from_workspace() -> anyhow::Result<()> {
    let env = TempEnv::create("plugin-ghost-cancel")?;
    env.disable_startup_plugins()?;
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

    let cleared = request(
        &mut host,
        1,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.ghost", "added": false }),
    )
    .await?;
    assert_eq!(cleared["ok"], true);
    assert_eq!(cleared["data"]["plugin_id"], "local.ghost");
    assert_eq!(cleared["data"]["installed"], false);
    assert_eq!(cleared["data"]["record"], json!(null));

    let after = request(
        &mut host,
        2,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(after["ok"], true);
    let remaining = after["data"]["items"]
        .as_array()
        .context("remaining plugins")?;
    assert!(remaining.is_empty());
    assert_eq!(after["data"]["category_counts"]["missing"], 0);

    let raw_entries = fs::read_to_string(cogx_dir.join("plugins.json"))?;
    let entries: Vec<serde_json::Value> = serde_json::from_str(&raw_entries)?;
    assert!(entries.is_empty());
    Ok(())
}
