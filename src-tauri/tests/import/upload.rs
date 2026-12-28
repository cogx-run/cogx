use super::has_log;
use crate::common::TempEnv;
use crate::common::build_zip_bytes;
use crate::common::connect_ws;
use crate::common::http_request_with_body;
use crate::common::read_system_logs;
use crate::common::request;
use anyhow::Context;
use serde_json::Value;
use serde_json::json;
use std::fs;

// 覆盖：zip 经 HTTP 流式上传到缓存，prepare 解压并交付候选，批量导入落盘、添加到工作区、记历史与日志。
#[tokio::test]
async fn uploads_zip_prepares_and_imports_plugins_end_to_end() -> anyhow::Result<()> {
    let env = TempEnv::create("import-zip")?;
    env.set_open_on_startup(false)?;
    let server = env.start_with_timeout(5).await?;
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

    let zip_bytes = build_zip_bytes(&[
        ("alpha/index.html", b"<html>alpha</html>"),
        ("alpha/assets/app.js", b"console.log(1)"),
        ("beta/index.html", b"<html>beta</html>"),
    ])?;
    let auth_header = format!("Bearer {host_token}");

    // 未带宿主令牌被拒绝，且不会创建会话
    let denied = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__plugin_api/import/upload?kind=zip&name=bundle.zip",
        &[],
        &zip_bytes,
    )
    .await?;
    assert_eq!(denied.status, 401);
    assert!(!env.import_root().exists());

    // 带宿主令牌上传成功，字节流落到缓存区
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
    assert_eq!(upload_body["status"], "uploaded");

    let meta_path = env.import_root().join(&staging_id).join("meta.json");
    let meta: Value = serde_json::from_str(&fs::read_to_string(&meta_path)?)?;
    assert_eq!(meta["kind"], "zip");
    assert_eq!(meta["source_name"], "bundle.zip");
    assert_eq!(meta["status"], "uploaded");
    assert_eq!(meta["size_bytes"], zip_bytes.len() as u64);
    assert_eq!(meta["file_count"], 1);
    assert_eq!(meta["imports"], json!([]));
    assert!(
        env.import_root()
            .join(&staging_id)
            .join("package.zip")
            .is_file()
    );

    // prepare 解压并返回候选预览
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
    assert_eq!(candidates[0]["kind"], "plugin");
    assert_eq!(candidates[0]["original_name"], "alpha");
    assert_eq!(candidates[0]["resource_name"], "alpha");
    assert_eq!(candidates[1]["original_name"], "beta");

    // 批量导入到工作区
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
    assert_eq!(outcome["staging_id"], staging_id);
    assert_eq!(outcome["ok"], true);
    assert_eq!(outcome["plugins"][0]["original_name"], "alpha");
    assert_eq!(outcome["plugins"][0]["plugin_id"], "local.alpha");
    assert_eq!(outcome["plugins"][0]["source"], "local");
    assert_eq!(outcome["plugins"][1]["plugin_id"], "local.beta");

    let alpha_dir = env.plugins.join("alpha");
    assert_eq!(
        fs::read_to_string(alpha_dir.join("index.html"))?,
        "<html>alpha</html>"
    );
    assert_eq!(
        fs::read_to_string(alpha_dir.join("assets").join("app.js"))?,
        "console.log(1)"
    );
    assert!(env.plugins.join("beta").join("index.html").is_file());
    // 导入直接复制进 plugins，工作区缓存目录下不残留导入临时目录
    assert!(
        !env.workspace
            .join(".cogx")
            .join("cache")
            .join("import")
            .exists()
    );

    // 自动添加到工作区且默认禁用
    let raw_entries = fs::read_to_string(env.workspace.join(".cogx").join("plugins.json"))?;
    let entries: Vec<Value> = serde_json::from_str(&raw_entries)?;
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["source"], "local");
    assert_eq!(entries[0]["plugin_name"], "alpha");
    assert_eq!(entries[0]["enabled"], false);
    assert_eq!(entries[1]["plugin_name"], "beta");

    // 会话记录追加导入历史，缓存文件仍保留
    let meta: Value = serde_json::from_str(&fs::read_to_string(&meta_path)?)?;
    assert_eq!(meta["status"], "imported");
    assert_eq!(meta["imports"][0]["workspace_id"], "w-00");
    assert_eq!(meta["imports"][0]["plugins"][0]["source"], "local");
    assert_eq!(meta["imports"][0]["plugins"][0]["plugin_name"], "alpha");
    assert_eq!(meta["imports"][0]["plugins"][1]["plugin_name"], "beta");
    assert!(
        env.import_root()
            .join(&staging_id)
            .join("package.zip")
            .is_file()
    );

    // 插件列表已刷新可见
    let listed = request(
        &mut host,
        4,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let plugins = listed["result"]["plugins"]
        .as_array()
        .context("plugins missing")?;
    assert_eq!(plugins.len(), 2);
    assert_eq!(plugins[0]["plugin_id"], "local.alpha");
    assert_eq!(plugins[0]["record"]["added"], true);
    assert_eq!(plugins[0]["record"]["enabled"], false);

    // 日志：上传开始/完成、解压完成、导入成功
    let logs = read_system_logs(&env.logs)?;
    assert!(has_log(&logs, "import.upload", "STARTED"));
    assert!(has_log(&logs, "import.upload", "COMPLETED"));
    assert!(has_log(&logs, "import.extract", "COMPLETED"));
    assert!(has_log(&logs, "plugin.import", "IMPORTED"));
    Ok(())
}

// 覆盖：HTML 大文件上传流式落盘，不设固定大小上限，超过默认 2 MiB 仍可完成。
#[tokio::test]
async fn large_html_upload_streams_without_size_limit() -> anyhow::Result<()> {
    let env = TempEnv::create("import-large")?;
    env.set_open_on_startup(false)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let auth_header = format!("Bearer {host_token}");
    let body = vec![b'a'; 3 * 1024 * 1024];
    let uploaded = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__plugin_api/import/upload?kind=html&name=large.html",
        &[("Authorization", auth_header.as_str())],
        &body,
    )
    .await?;
    assert_eq!(uploaded.status, 200);
    let upload_body: Value = serde_json::from_str(&uploaded.body_text()?)?;
    assert_eq!(upload_body["status"], "extracted");
    let staging_id = upload_body["staging_id"]
        .as_str()
        .context("staging id missing")?
        .to_string();
    let meta: Value = serde_json::from_str(&fs::read_to_string(
        env.import_root().join(&staging_id).join("meta.json"),
    )?)?;
    assert_eq!(meta["size_bytes"], body.len() as u64);
    assert_eq!(meta["kind"], "html");
    Ok(())
}

// 覆盖：上传端点的路由与路径校验边界——插件域 404、目录 PUT 非法路径 400。
#[tokio::test]
async fn upload_routes_reject_plugin_domain_and_unsafe_paths() -> anyhow::Result<()> {
    let env = TempEnv::create("import-boundary")?;
    env.set_open_on_startup(false)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let auth_header = format!("Bearer {host_token}");

    // 插件域访问上传端点直接 404，即使带宿主令牌
    let plugin_host = format!("demo.local.w-00.localhost:{port}");
    let denied = http_request_with_body(
        port,
        "POST",
        Some(&plugin_host),
        "/__plugin_api/import/upload?kind=zip&name=bundle.zip",
        &[("Authorization", auth_header.as_str())],
        b"data",
    )
    .await?;
    assert_eq!(denied.status, 404);

    // 目录上传中非法相对路径被拒绝
    let begun = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__plugin_api/import/begin?name=bundle",
        &[("Authorization", auth_header.as_str())],
        &[],
    )
    .await?;
    assert_eq!(begun.status, 200);
    let begun_body: Value = serde_json::from_str(&begun.body_text()?)?;
    let staging_id = begun_body["staging_id"]
        .as_str()
        .context("directory staging id")?
        .to_string();
    for bad_path in [
        "..%2Fescape.txt",
        ".hidden",
        "plugin/__plugin_api/x.txt",
        "a%2F..%2Fb.txt",
    ] {
        let response = http_request_with_body(
            port,
            "PUT",
            Some(&host_host),
            &format!("/__plugin_api/import/file?staging_id={staging_id}&path={bad_path}"),
            &[("Authorization", auth_header.as_str())],
            b"x",
        )
        .await?;
        assert_eq!(response.status, 400, "path should be rejected: {bad_path}");
    }
    // 会话仍可继续上传合法文件
    let good = http_request_with_body(
        port,
        "PUT",
        Some(&host_host),
        &format!("/__plugin_api/import/file?staging_id={staging_id}&path=ok/index.html"),
        &[("Authorization", auth_header.as_str())],
        b"<html>ok</html>",
    )
    .await?;
    assert_eq!(good.status, 200);
    Ok(())
}
