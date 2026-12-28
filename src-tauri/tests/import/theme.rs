// 主题源码导入集成测试：覆盖 zip 同时含插件与主题、端到端落盘、主题列表与缓存历史，以及非法同名目录追号。

use crate::common::TempEnv;
use crate::common::build_zip_bytes;
use crate::common::connect_ws;
use crate::common::http_request_with_body;
use crate::common::request;
use anyhow::Context;
use serde_json::Value;
use serde_json::json;
use std::fs;

// 覆盖：zip 同时含插件与主题时经 HTTP 上传、prepare 返回两类候选、commit 落盘并出现在主题列表与缓存历史。
#[tokio::test]
async fn uploads_zip_with_plugin_and_theme_end_to_end() -> anyhow::Result<()> {
    let env = TempEnv::create("import-theme")?;
    env.set_open_on_startup(false)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let auth_header = format!("Bearer {host_token}");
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

    let theme_meta =
        br#"{"title":"\u6696\u8272\u4e3b\u9898","ui":["*"],"style":{"common":["theme.css"]}}"#;
    let zip_bytes = build_zip_bytes(&[
        ("alpha/index.html", b"<html>alpha</html>"),
        ("warm-theme/meta.json", theme_meta),
        ("warm-theme/theme.css", b":root { --warm: 1; }"),
    ])?;
    let uploaded = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__plugin_api/import/upload?kind=zip&name=bundle.zip",
        &[("Authorization", auth_header.as_str())],
        &zip_bytes,
    )
    .await?;
    assert_eq!(uploaded.status, 200);
    let upload_body: Value = serde_json::from_str(&uploaded.body_text()?)?;
    let staging_id = upload_body["staging_id"]
        .as_str()
        .context("staging id missing")?
        .to_string();

    let prepared = request(
        &mut host,
        2,
        &host_token,
        "plugin.import.prepare",
        json!({ "staging_id": staging_id }),
    )
    .await?;
    assert_eq!(prepared["ok"], true);
    let candidates = prepared["result"]["candidates"]
        .as_array()
        .context("candidates missing")?;
    assert_eq!(candidates.len(), 2);
    let plugin_candidate = candidates
        .iter()
        .find(|item| item["kind"] == "plugin")
        .context("plugin candidate missing")?;
    assert_eq!(plugin_candidate["original_name"], "alpha");
    assert_eq!(plugin_candidate["resource_name"], "alpha");
    assert_eq!(plugin_candidate["title"], Value::Null);
    let theme_candidate = candidates
        .iter()
        .find(|item| item["kind"] == "theme")
        .context("theme candidate missing")?;
    assert_eq!(theme_candidate["original_name"], "warm-theme");
    assert_eq!(theme_candidate["resource_name"], "warm-theme");
    assert_eq!(theme_candidate["title"], "暖色主题");

    let imported = request(
        &mut host,
        3,
        &host_token,
        "plugin.import.commit",
        json!({ "workspace_id": "w-00", "staging_ids": [staging_id] }),
    )
    .await?;
    assert_eq!(imported["ok"], true);
    let outcome = &imported["result"]["outcomes"][0];
    assert_eq!(outcome["ok"], true);
    assert_eq!(outcome["plugins"].as_array().context("plugins")?.len(), 1);
    assert_eq!(outcome["plugins"][0]["plugin_id"], "local.alpha");
    assert_eq!(outcome["themes"].as_array().context("themes")?.len(), 1);
    assert_eq!(outcome["themes"][0]["original_name"], "warm-theme");
    assert_eq!(outcome["themes"][0]["theme_id"], "local.warm-theme");
    assert_eq!(outcome["themes"][0]["source"], "local");
    assert_eq!(outcome["themes"][0]["theme_name"], "warm-theme");

    let theme_dir = env
        .workspace
        .join(".cogx")
        .join("themes")
        .join("warm-theme");
    assert!(theme_dir.join("meta.json").is_file());
    assert!(theme_dir.join("theme.css").is_file());
    assert!(env.plugins.join("alpha").join("index.html").is_file());
    assert!(!env.plugins.join("warm-theme").exists());

    // 主题不进入插件添加到工作区清单
    let raw_entries = fs::read_to_string(env.workspace.join(".cogx").join("plugins.json"))?;
    let entries: Vec<Value> = serde_json::from_str(&raw_entries)?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["plugin_name"], "alpha");

    // 工作区主题列表能直接扫描到导入的主题
    let listed = request(
        &mut host,
        4,
        &host_token,
        "theme.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(listed["ok"], true);
    let themes = listed["result"]["themes"]
        .as_array()
        .context("themes missing")?;
    let imported_theme = themes
        .iter()
        .find(|item| item["theme_id"] == "local.warm-theme")
        .context("imported theme missing from theme.list")?;
    assert_eq!(imported_theme["title"], "暖色主题");
    assert_eq!(imported_theme["source"], "local");

    // 缓存会话历史同时记录插件与主题
    let cache = request(&mut host, 5, &host_token, "cache.list", json!({})).await?;
    let sessions = cache["result"]["sessions"]
        .as_array()
        .context("sessions missing")?;
    let session = sessions
        .iter()
        .find(|item| item["staging_id"] == staging_id)
        .context("session missing")?;
    assert_eq!(session["imports"][0]["plugins"][0]["plugin_name"], "alpha");
    assert_eq!(
        session["imports"][0]["themes"][0]["theme_name"],
        "warm-theme"
    );
    Ok(())
}

// 覆盖：工作区已有同名但非法的插件/主题目录时，导入按占用追号且不覆盖已有目录。
#[tokio::test]
async fn import_suffixes_occupied_invalid_directories() -> anyhow::Result<()> {
    let env = TempEnv::create("import-theme-occupied")?;
    env.set_open_on_startup(false)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let auth_header = format!("Bearer {host_token}");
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

    // 预置同名但缺少入口的插件目录与缺少 meta.json 的主题目录，导入应避让并追号。
    let occupied_plugin = env.plugins.join("alpha");
    fs::create_dir_all(&occupied_plugin)?;
    fs::write(occupied_plugin.join("junk.txt"), "keep-plugin")?;
    let occupied_theme = env
        .workspace
        .join(".cogx")
        .join("themes")
        .join("warm-theme");
    fs::create_dir_all(&occupied_theme)?;
    fs::write(occupied_theme.join("junk.txt"), "keep-theme")?;

    let theme_meta =
        br#"{"title":"\u6696\u8272\u4e3b\u9898","ui":["*"],"style":{"common":["theme.css"]}}"#;
    let zip_bytes = build_zip_bytes(&[
        ("alpha/index.html", b"<html>alpha</html>"),
        ("warm-theme/meta.json", theme_meta),
        ("warm-theme/theme.css", b":root { --warm: 1; }"),
    ])?;
    let uploaded = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__plugin_api/import/upload?kind=zip&name=bundle.zip",
        &[("Authorization", auth_header.as_str())],
        &zip_bytes,
    )
    .await?;
    assert_eq!(uploaded.status, 200);
    let upload_body: Value = serde_json::from_str(&uploaded.body_text()?)?;
    let staging_id = upload_body["staging_id"]
        .as_str()
        .context("staging id missing")?
        .to_string();
    let prepared = request(
        &mut host,
        2,
        &host_token,
        "plugin.import.prepare",
        json!({ "staging_id": staging_id }),
    )
    .await?;
    assert_eq!(prepared["ok"], true);
    let imported = request(
        &mut host,
        3,
        &host_token,
        "plugin.import.commit",
        json!({ "workspace_id": "w-00", "staging_ids": [staging_id] }),
    )
    .await?;
    assert_eq!(imported["ok"], true);
    let outcome = &imported["result"]["outcomes"][0];
    assert_eq!(outcome["ok"], true);
    assert_eq!(outcome["plugins"][0]["plugin_name"], "alpha-1");
    assert_eq!(outcome["themes"][0]["theme_name"], "warm-theme-1");
    assert_eq!(
        fs::read_to_string(occupied_plugin.join("junk.txt"))?,
        "keep-plugin"
    );
    assert_eq!(
        fs::read_to_string(occupied_theme.join("junk.txt"))?,
        "keep-theme"
    );
    assert!(env.plugins.join("alpha-1").join("index.html").is_file());
    assert!(
        env.workspace
            .join(".cogx")
            .join("themes")
            .join("warm-theme-1")
            .join("meta.json")
            .is_file()
    );
    Ok(())
}
