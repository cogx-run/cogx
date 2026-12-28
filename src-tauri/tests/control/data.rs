use crate::common;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::request;
use anyhow::Context;
use cogx_core::ImportKind;
use cogx_core::create_session;
use serde_json::Value;
use serde_json::json;
use std::fs;

// 覆盖：数据报告与 usage 日志、残留扫描与单类/一键清理、缓存列表与清理。
#[tokio::test]
async fn data_residual_and_cache_management_api() -> anyhow::Result<()> {
    let env = TempEnv::create("control-data")?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let cogx_dir = env.workspace.join(".cogx");
    fs::create_dir_all(cogx_dir.join("storage").join("local.alpha"))?;
    fs::write(
        cogx_dir
            .join("storage")
            .join("local.alpha")
            .join("data.bin"),
        b"0123456789",
    )?;
    fs::create_dir_all(cogx_dir.join("storage").join("local.ghost"))?;
    fs::write(
        cogx_dir
            .join("storage")
            .join("local.ghost")
            .join("data.bin"),
        b"123456",
    )?;
    fs::create_dir_all(cogx_dir.join("auth"))?;
    fs::write(
        cogx_dir.join("auth").join("local.ghost.json"),
        b"{\"quota_mb\":1024}",
    )?;
    fs::create_dir_all(cogx_dir.join("config"))?;
    fs::write(
        cogx_dir.join("config").join("local.ghost.json"),
        b"{\"a\":1}",
    )?;
    fs::create_dir_all(cogx_dir.join("backups").join("plugins").join("local.ghost"))?;
    fs::write(
        cogx_dir
            .join("backups")
            .join("plugins")
            .join("local.ghost")
            .join("old.txt"),
        b"old",
    )?;

    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    // 数据报告：alpha 代码与数据占用、配额默认 1024 MB、显式采样写入 usage 日志
    let report_resp = request(
        &mut host,
        1,
        &host_token,
        "data.report",
        json!({ "workspace_id": "w-00", "record_usage": true }),
    )
    .await?;
    assert_eq!(report_resp["ok"], true);
    let plugins = report_resp["result"]["report"]["plugins"]
        .as_array()
        .context("report plugins")?;
    let alpha = plugins
        .iter()
        .find(|item| item["plugin_id"] == "local.alpha")
        .context("alpha data entry missing")?;
    assert_eq!(alpha["data_bytes"], 10);
    assert!(alpha["code_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(alpha["last_write_at"].is_number());
    let total_data: u64 = plugins
        .iter()
        .map(|item| item["data_bytes"].as_u64().unwrap_or(0))
        .sum();
    assert_eq!(total_data, 10);
    server.state.flush_logs();
    let usage_dir = env.logs.join("usage");
    assert!(usage_dir.is_dir());
    let mut usage_found = false;
    for entry in fs::read_dir(&usage_dir)? {
        let entry = entry?;
        let text = fs::read_to_string(entry.path())?;
        for line in text.lines() {
            let record: Value = serde_json::from_str(line)?;
            if record["plugin_id"] == "local.alpha" && record["data_bytes"] == 10 {
                assert_eq!(record["type"], "usage");
                assert!(record.get("cogx_memory_bytes").is_none());
                usage_found = true;
            }
        }
    }
    assert!(usage_found, "usage log snapshot missing");

    // 残留扫描：只列出未添加到工作区的 ghost，alpha 不在其中
    let residual = request(
        &mut host,
        2,
        &host_token,
        "data.residuals",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let entries = residual["result"]["report"]["entries"]
        .as_array()
        .context("residual entries")?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["plugin_id"], "local.ghost");
    assert_eq!(entries[0]["has_storage"], true);
    assert_eq!(entries[0]["has_auth"], true);
    assert_eq!(entries[0]["has_config"], true);
    assert_eq!(entries[0]["has_backups"], true);
    assert_eq!(entries[0]["has_code"], false);
    assert!(entries[0]["size_bytes"].as_u64().unwrap_or(0) > 0);

    // 单类清理：重置配置、删除存储、清除授权
    let reset_config = request(
        &mut host,
        3,
        &host_token,
        "data.cleanup",
        json!({ "workspace_id": "w-00", "plugin_id": "local.ghost", "target": "config" }),
    )
    .await?;
    assert_eq!(reset_config["ok"], true);
    assert!(reset_config["result"]["freed_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(!cogx_dir.join("config").join("local.ghost.json").exists());

    let delete_storage = request(
        &mut host,
        4,
        &host_token,
        "data.cleanup",
        json!({ "workspace_id": "w-00", "plugin_id": "local.ghost", "target": "storage" }),
    )
    .await?;
    assert_eq!(delete_storage["ok"], true);
    assert_eq!(delete_storage["result"]["freed_bytes"], 6);
    assert!(!cogx_dir.join("storage").join("local.ghost").exists());

    let clear_auth = request(
        &mut host,
        5,
        &host_token,
        "data.cleanup",
        json!({ "workspace_id": "w-00", "plugin_id": "local.ghost", "target": "auth" }),
    )
    .await?;
    assert_eq!(clear_auth["ok"], true);
    assert!(!cogx_dir.join("auth").join("local.ghost.json").exists());

    // 一键清理：剩余备份也被清掉，添加到工作区插件的存储不受影响
    let cleanup_all = request(
        &mut host,
        6,
        &host_token,
        "data.cleanup",
        json!({ "workspace_id": "w-00", "target": "all" }),
    )
    .await?;
    assert_eq!(cleanup_all["ok"], true);
    assert_eq!(cleanup_all["result"]["plugin_count"], 1);
    assert!(cleanup_all["result"]["freed_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(
        !cogx_dir
            .join("backups")
            .join("plugins")
            .join("local.ghost")
            .exists()
    );
    assert!(cogx_dir.join("storage").join("local.alpha").exists());
    let residual_after = request(
        &mut host,
        7,
        &host_token,
        "data.residuals",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(residual_after["result"]["report"]["entries"], json!([]));

    // 添加到工作区插件的“重置数据”：清空存储目录并同步内存占用
    let reset_alpha = request(
        &mut host,
        8,
        &host_token,
        "data.cleanup",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "target": "storage" }),
    )
    .await?;
    assert_eq!(reset_alpha["ok"], true);
    assert_eq!(reset_alpha["result"]["freed_bytes"], 10);
    assert!(!cogx_dir.join("storage").join("local.alpha").exists());
    let report_after = request(
        &mut host,
        9,
        &host_token,
        "data.report",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let alpha_after = report_after["result"]["report"]["plugins"]
        .as_array()
        .context("report plugins after reset")?
        .iter()
        .find(|item| item["plugin_id"] == "local.alpha")
        .context("alpha data entry missing after reset")?;
    assert_eq!(alpha_after["data_bytes"], 0);

    // 缓存管理：创建导入会话、列表展示、按会话清理
    let (staging_id, _meta) =
        create_session(&env.import_root(), ImportKind::Html, "demo.html", None, 100)?;
    fs::write(
        env.import_root().join(&staging_id).join("junk.bin"),
        b"1234",
    )?;
    let cache_list = request(&mut host, 10, &host_token, "cache.list", json!({})).await?;
    assert_eq!(cache_list["ok"], true);
    let sessions = cache_list["result"]["sessions"]
        .as_array()
        .context("cache sessions")?;
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0]["staging_id"], staging_id.as_str());
    assert_eq!(sessions[0]["source_name"], "demo.html");
    let cache_clean = request(
        &mut host,
        11,
        &host_token,
        "cache.clean",
        json!({ "staging_ids": [staging_id], "clear_all": false }),
    )
    .await?;
    assert_eq!(cache_clean["ok"], true);
    assert_eq!(cache_clean["result"]["removed_sessions"], 1);
    assert!(cache_clean["result"]["freed_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(!env.import_root().join(&staging_id).exists());
    let cache_empty = request(&mut host, 12, &host_token, "cache.list", json!({})).await?;
    assert_eq!(cache_empty["result"]["sessions"], json!([]));
    Ok(())
}
