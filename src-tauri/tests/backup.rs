// 安全备份集成测试：覆盖删除生成快照、列表、关闭工作区回退、回退前快照与过期清理。

mod common;

use anyhow::Context;
use common::TempEnv;
use common::connect_ws;
use common::request;
use serde_json::Value;
use serde_json::json;
use std::fs;

const DEMO_HTML_V1: &str = r#"<!DOCTYPE html><html><head><title>Demo</title>
<script id="cogx-meta" type="application/json">{"title":"Demo","version":"1.0.0"}</script>
</head><body>demo v1</body></html>"#;

const DEMO_HTML_V2: &str = r#"<!DOCTYPE html><html><head><title>Demo</title>
<script id="cogx-meta" type="application/json">{"title":"Demo","version":"2.0.0"}</script>
</head><body>demo v2</body></html>"#;

// 读取工作区 plugins.json 条目数组。
fn read_store_entries(env: &TempEnv) -> anyhow::Result<Vec<Value>> {
    let path = env.workspace.join(".cogx").join("plugins.json");
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

// 按插件标识从插件列表结果中取出条目。
fn find_plugin(plugins: &[Value], plugin_id: &str) -> Option<Value> {
    plugins
        .iter()
        .find(|item| item["plugin_id"] == plugin_id)
        .cloned()
}

// 覆盖：删除生成快照 → 列表 → 关闭工作区仍可回退 → 回退前先快照当前版本 → 按条数清理。
#[tokio::test]
async fn backups_list_restore_and_cleanup_round_trip() -> anyhow::Result<()> {
    let env = TempEnv::create("backup")?;
    env.set_open_on_startup(false)?;
    let plugin_dir = env.add_plugin("demo", DEMO_HTML_V1)?;
    // 关闭随工作区启动，避免打开工作区时自动拉起实例导致无法删除。
    let store_path = env.workspace.join(".cogx").join("plugins.json");
    let mut entries: Vec<Value> = serde_json::from_str(&fs::read_to_string(&store_path)?)?;
    for entry in &mut entries {
        entry["open_with_workspace"] = json!(false);
    }
    fs::write(&store_path, serde_json::to_vec_pretty(&entries)?)?;
    let server = env.start().await?;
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

    // 删除插件：源码快照进 backups，源码目录移除，plugins.json 条目删除
    let deleted = request(
        &mut host,
        2,
        &host_token,
        "plugin.delete",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo" }),
    )
    .await?;
    assert_eq!(deleted["ok"], true);
    assert!(!plugin_dir.exists());
    assert!(read_store_entries(&env)?.is_empty());

    let listed = request(&mut host, 3, &host_token, "backup.list", json!({})).await?;
    assert_eq!(listed["ok"], true);
    let backups = listed["result"]["backups"]
        .as_array()
        .context("backup list")?;
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0]["kind"], "plugin");
    assert_eq!(backups[0]["workspace_id"], "w-00");
    assert_eq!(backups[0]["target_id"], "local.demo");
    assert_eq!(backups[0]["version"], "1.0.0");
    assert_eq!(backups[0]["in_use"], false);
    assert!(backups[0]["size_bytes"].as_u64().unwrap_or(0) > 0);
    let backup_name = backups[0]["name"]
        .as_str()
        .context("backup name")?
        .to_string();

    // 工作区关闭时也能按磁盘快照回退
    let closed = request(
        &mut host,
        4,
        &host_token,
        "workspace.close",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(closed["ok"], true);
    let restored = request(
        &mut host,
        5,
        &host_token,
        "backup.restore",
        json!({
            "kind": "plugin",
            "workspace_id": "w-00",
            "target_id": "local.demo",
            "name": backup_name
        }),
    )
    .await?;
    assert_eq!(restored["ok"], true);
    assert_eq!(restored["result"]["restored"], true);
    assert_eq!(
        fs::read_to_string(plugin_dir.join("index.html"))?,
        DEMO_HTML_V1
    );
    let entries = read_store_entries(&env)?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["plugin_name"], "demo");
    assert_eq!(entries[0]["favorited"], true);
    assert_eq!(entries[0]["enabled"], false);

    // 重新打开工作区：插件恢复为已安装、已收藏、默认禁用
    let reopened = request(
        &mut host,
        6,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(reopened["ok"], true);
    let plugins_result = request(
        &mut host,
        7,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let plugins = plugins_result["result"]["plugins"]
        .as_array()
        .context("plugin list")?;
    let demo = find_plugin(plugins, "local.demo").context("demo plugin view")?;
    assert_eq!(demo["installed"], true);
    assert_eq!(demo["record"]["favorited"], true);
    assert_eq!(demo["record"]["enabled"], false);
    assert_eq!(demo["meta"]["version"], "1.0.0");

    // 当前版本已是 2.0.0：回退旧快照前先自动快照当前版本
    fs::write(plugin_dir.join("index.html"), DEMO_HTML_V2)?;
    let restored_again = request(
        &mut host,
        8,
        &host_token,
        "backup.restore",
        json!({
            "kind": "plugin",
            "workspace_id": "w-00",
            "target_id": "local.demo",
            "name": backup_name
        }),
    )
    .await?;
    assert_eq!(restored_again["ok"], true);
    assert_eq!(
        fs::read_to_string(plugin_dir.join("index.html"))?,
        DEMO_HTML_V1
    );

    let listed_after = request(
        &mut host,
        9,
        &host_token,
        "backup.list",
        json!({ "workspace_id": "w-00", "kind": "plugin", "target_id": "local.demo" }),
    )
    .await?;
    let backups_after = listed_after["result"]["backups"]
        .as_array()
        .context("backup list after restore")?;
    assert_eq!(backups_after.len(), 2);
    let mut versions: Vec<String> = Vec::new();
    for item in backups_after {
        versions.push(item["version"].as_str().unwrap_or("").to_string());
    }
    versions.sort();
    assert_eq!(versions, vec!["1.0.0".to_string(), "2.0.0".to_string()]);

    // 清理参数缺失被拒
    let invalid_cleanup = request(
        &mut host,
        10,
        &host_token,
        "backup.cleanup",
        json!({ "kind": "plugin", "workspace_id": "w-00", "target_id": "local.demo" }),
    )
    .await?;
    assert_eq!(invalid_cleanup["ok"], false);
    assert_eq!(invalid_cleanup["error"]["code"], "INVALID_ARGUMENT");

    // 按保留条数清理：只留最新一份
    let cleaned = request(
        &mut host,
        11,
        &host_token,
        "backup.cleanup",
        json!({
            "kind": "plugin",
            "workspace_id": "w-00",
            "target_id": "local.demo",
            "keep_count": 1
        }),
    )
    .await?;
    assert_eq!(cleaned["ok"], true);
    assert_eq!(cleaned["result"]["deleted_backups"], 1);
    assert!(cleaned["result"]["freed_bytes"].as_u64().unwrap_or(0) > 0);

    let remaining = request(
        &mut host,
        12,
        &host_token,
        "backup.list",
        json!({ "workspace_id": "w-00", "kind": "plugin", "target_id": "local.demo" }),
    )
    .await?;
    let remaining_backups = remaining["result"]["backups"]
        .as_array()
        .context("remaining backups")?;
    assert_eq!(remaining_backups.len(), 1);
    Ok(())
}

// 覆盖：主题删除生成快照 → 按类别列出 → 回退恢复主题目录 → 回退前快照当前版本 → 按条数清理。
#[tokio::test]
async fn theme_backups_list_restore_and_cleanup_round_trip() -> anyhow::Result<()> {
    let env = TempEnv::create("theme-backup")?;
    env.set_open_on_startup(false)?;
    let server = env.start().await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;
    let theme_dir = env.workspace.join(".cogx").join("themes").join("demo");
    fs::create_dir_all(&theme_dir)?;
    fs::write(
        theme_dir.join("meta.json"),
        r#"{"title":"Demo","version":"1.0.0","ui":["*"]}"#,
    )?;
    fs::write(theme_dir.join("common.css"), "body { color: red; }")?;

    let deleted = request(
        &mut host,
        1,
        &host_token,
        "theme.delete",
        json!({ "workspace_id": "w-00", "theme_id": "local.demo" }),
    )
    .await?;
    assert_eq!(deleted["ok"], true);
    assert!(!theme_dir.exists());

    let listed = request(
        &mut host,
        2,
        &host_token,
        "backup.list",
        json!({ "kind": "theme", "target_id": "local.demo" }),
    )
    .await?;
    assert_eq!(listed["ok"], true);
    let backups = listed["result"]["backups"]
        .as_array()
        .context("theme backups")?;
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0]["kind"], "theme");
    assert_eq!(backups[0]["workspace_id"], "w-00");
    assert_eq!(backups[0]["target_id"], "local.demo");
    assert_eq!(backups[0]["version"], "1.0.0");
    let backup_name = backups[0]["name"]
        .as_str()
        .context("theme backup name")?
        .to_string();

    let restored = request(
        &mut host,
        3,
        &host_token,
        "backup.restore",
        json!({
            "kind": "theme",
            "workspace_id": "w-00",
            "target_id": "local.demo",
            "name": backup_name
        }),
    )
    .await?;
    assert_eq!(restored["ok"], true);
    assert_eq!(
        fs::read_to_string(theme_dir.join("common.css"))?,
        "body { color: red; }"
    );

    // 当前主题内容改变后再次回退：先为当前版本留快照，列表变为两份
    fs::write(theme_dir.join("common.css"), "body { color: blue; }")?;
    let restored_again = request(
        &mut host,
        4,
        &host_token,
        "backup.restore",
        json!({
            "kind": "theme",
            "workspace_id": "w-00",
            "target_id": "local.demo",
            "name": backup_name
        }),
    )
    .await?;
    assert_eq!(restored_again["ok"], true);
    let listed_after = request(
        &mut host,
        5,
        &host_token,
        "backup.list",
        json!({ "workspace_id": "w-00", "kind": "theme", "target_id": "local.demo" }),
    )
    .await?;
    let backups_after = listed_after["result"]["backups"]
        .as_array()
        .context("theme backups after restore")?;
    assert_eq!(backups_after.len(), 2);

    let cleaned = request(
        &mut host,
        6,
        &host_token,
        "backup.cleanup",
        json!({
            "kind": "theme",
            "workspace_id": "w-00",
            "target_id": "local.demo",
            "keep_count": 1
        }),
    )
    .await?;
    assert_eq!(cleaned["ok"], true);
    assert_eq!(cleaned["result"]["deleted_backups"], 1);
    Ok(())
}
