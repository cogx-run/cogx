use super::has_log;
use super::read_only_session_meta;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::http_request_with_body;
use crate::common::read_system_logs;
use crate::common::request;
use anyhow::Context;
use cogx_core::import::ImportKind;
use cogx_core::import::create_session;
use cogx_core::time::now_unix_ms;
use serde_json::Value;
use serde_json::json;
use std::fs;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

// 覆盖：文件夹逐文件上传、缺 index.html 失败提示、单个 HTML 上传后命名导入。
#[tokio::test]
async fn directory_html_upload_and_missing_index_flows() -> anyhow::Result<()> {
    let env = TempEnv::create("import-dir")?;
    env.disable_startup_plugins()?;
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

    // 文件夹上传：begin 拿 staging_id，再逐文件 PUT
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
    let dir_staging = begun_body["staging_id"]
        .as_str()
        .context("directory staging id")?
        .to_string();
    let put_file = http_request_with_body(
        port,
        "PUT",
        Some(&host_host),
        &format!("/__plugin_api/import/file?staging_id={dir_staging}&path=sub/index.html"),
        &[("Authorization", auth_header.as_str())],
        b"<html>sub</html>",
    )
    .await?;
    assert_eq!(put_file.status, 200);
    let put_body: Value = serde_json::from_str(&put_file.body_text()?)?;
    assert_eq!(put_body["file_count"], 1);
    assert_eq!(put_body["size_bytes"], 16);
    let put_css = http_request_with_body(
        port,
        "PUT",
        Some(&host_host),
        &format!("/__plugin_api/import/file?staging_id={dir_staging}&path=sub/style.css"),
        &[("Authorization", auth_header.as_str())],
        b"body{}",
    )
    .await?;
    assert_eq!(put_css.status, 200);

    let prepared = request(
        &mut host,
        2,
        &host_token,
        "import.prepare",
        json!({ "staging_id": dir_staging }),
    )
    .await?;
    assert_eq!(prepared["ok"], true);
    assert_eq!(prepared["data"]["candidates"][0]["original_name"], "sub");
    let imported = request(
        &mut host,
        3,
        &host_token,
        "import.commit",
        json!({ "workspace_id": "w-00", "staging_ids": [dir_staging] }),
    )
    .await?;
    assert_eq!(imported["data"]["outcomes"][0]["ok"], true);
    assert_eq!(
        fs::read_to_string(env.plugins.join("sub").join("style.css"))?,
        "body{}"
    );

    // 缺少 index.html：导入失败返回 INVALID_ARGUMENT 与明确说明
    let plain_begin = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__plugin_api/import/begin?name=plain",
        &[("Authorization", auth_header.as_str())],
        &[],
    )
    .await?;
    let plain_body: Value = serde_json::from_str(&plain_begin.body_text()?)?;
    let plain_staging = plain_body["staging_id"]
        .as_str()
        .context("plain staging id")?
        .to_string();
    let put_readme = http_request_with_body(
        port,
        "PUT",
        Some(&host_host),
        &format!("/__plugin_api/import/file?staging_id={plain_staging}&path=docs/readme.txt"),
        &[("Authorization", auth_header.as_str())],
        b"text",
    )
    .await?;
    assert_eq!(put_readme.status, 200);
    let plain_prepared = request(
        &mut host,
        4,
        &host_token,
        "import.prepare",
        json!({ "staging_id": plain_staging }),
    )
    .await?;
    assert_eq!(plain_prepared["ok"], true);
    assert_eq!(plain_prepared["data"]["candidates"], json!([]));
    let plain_imported = request(
        &mut host,
        5,
        &host_token,
        "import.commit",
        json!({ "workspace_id": "w-00", "staging_ids": [plain_staging] }),
    )
    .await?;
    assert_eq!(plain_imported["ok"], true);
    let failed_outcome = &plain_imported["data"]["outcomes"][0];
    assert_eq!(failed_outcome["ok"], false);
    assert_eq!(failed_outcome["error_code"], "INVALID_ARGUMENT");
    assert!(
        failed_outcome["error_message"]
            .as_str()
            .unwrap_or("")
            .contains("no plugin or theme detected")
    );
    let plain_meta_path = env.import_root().join(&plain_staging).join("meta.json");
    let plain_meta: Value = serde_json::from_str(&fs::read_to_string(&plain_meta_path)?)?;
    assert_eq!(plain_meta["status"], "import_failed");
    assert!(
        plain_meta["error"]
            .as_str()
            .unwrap_or("")
            .contains("no plugin or theme detected")
    );

    // 剪贴板单 HTML 组合流程：上传原始 HTML 到缓存，prepare 解析标题，commit 二次命名并写回标题
    let html_source = "<html><head><title>我的便签</title></head><body>note</body></html>";
    let html_upload = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__plugin_api/import/upload?kind=html&name=clipboard.html",
        &[("Authorization", auth_header.as_str())],
        html_source.as_bytes(),
    )
    .await?;
    assert_eq!(html_upload.status, 200);
    let html_upload_body: Value = serde_json::from_str(&html_upload.body_text()?)?;
    let html_staging = html_upload_body["staging_id"]
        .as_str()
        .context("html staging id")?
        .to_string();
    let html_prepared = request(
        &mut host,
        6,
        &host_token,
        "import.prepare",
        json!({ "staging_id": html_staging }),
    )
    .await?;
    assert_eq!(html_prepared["ok"], true);
    assert_eq!(html_prepared["data"]["candidates"][0]["title"], "我的便签");
    let html_imported = request(
        &mut host,
        7,
        &host_token,
        "import.commit",
        json!({
            "workspace_id": "w-00",
            "staging_ids": [html_staging],
            "overrides": [{
                "staging_id": html_staging,
                "plugin_name": "custom-note",
                "title": "新标题"
            }]
        }),
    )
    .await?;
    assert_eq!(html_imported["ok"], true);
    let outcome = &html_imported["data"]["outcomes"][0];
    assert_eq!(outcome["ok"], true);
    assert_eq!(outcome["source_name"], "clipboard.html");
    assert_eq!(outcome["plugins"][0]["original_name"], "我的便签");
    assert_eq!(outcome["plugins"][0]["plugin_name"], "custom-note");
    assert_eq!(outcome["plugins"][0]["plugin_id"], "local.custom-note");
    let imported_html = fs::read_to_string(env.plugins.join("custom-note").join("index.html"))?;
    assert!(imported_html.contains("<title>新标题</title>"));
    assert!(!imported_html.contains("我的便签"));
    let html_meta: Value = serde_json::from_str(&fs::read_to_string(
        env.import_root().join(&html_staging).join("meta.json"),
    )?)?;
    assert_eq!(html_meta["status"], "imported");
    assert_eq!(
        html_meta["imports"][0]["plugins"][0]["plugin_name"],
        "custom-note"
    );

    // 日志覆盖上传完成、解压完成与两种导入结果
    let logs = read_system_logs(&env.logs)?;
    assert!(has_log(&logs, "import.upload", "COMPLETED"));
    assert!(has_log(&logs, "plugin.import", "IMPORTED"));
    assert!(has_log(&logs, "plugin.import", "IMPORT_FAILED"));
    Ok(())
}

// 覆盖：服务启动只把中断会话标记 interrupted 并记日志，缓存文件保留不删除。
#[tokio::test]
async fn startup_marks_interrupted_sessions_and_keeps_cache_files() -> anyhow::Result<()> {
    let env = TempEnv::create("import-startup")?;
    env.disable_startup_plugins()?;
    let import_root = env.import_root();
    fs::create_dir_all(&import_root)?;
    let (staging_id, _meta) = create_session(
        &import_root,
        ImportKind::Zip,
        "pending.zip",
        None,
        now_unix_ms(),
    )?;
    let partial = import_root.join(&staging_id).join("package.zip");
    fs::write(&partial, b"partial")?;

    let _server = env.start_with_timeout(5).await?;
    let meta: Value = serde_json::from_str(&fs::read_to_string(
        import_root.join(&staging_id).join("meta.json"),
    )?)?;
    assert_eq!(meta["status"], "interrupted");
    assert!(meta["error"].is_string());
    // 不主动删除缓存文件
    assert_eq!(fs::read(&partial)?, b"partial");
    let logs = read_system_logs(&env.logs)?;
    assert!(has_log(&logs, "import.upload", "INTERRUPTED"));
    Ok(())
}

// 覆盖：上传请求中途断开时标记 interrupted、保留缓存并记录 ABORTED 日志。
#[tokio::test]
async fn aborted_upload_is_marked_and_logged() -> anyhow::Result<()> {
    let env = TempEnv::create("import-abort")?;
    env.disable_startup_plugins()?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let auth_header = format!("Bearer {host_token}");

    let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
    let request_text = format!(
        "POST /__plugin_api/import/upload?kind=zip&name=broken.zip HTTP/1.1\r\nHost: {host_host}\r\nAuthorization: {auth_header}\r\nContent-Length: 100000\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request_text.as_bytes()).await?;
    stream.write_all(b"partial-bytes").await?;
    tokio::time::sleep(Duration::from_millis(50)).await;
    drop(stream);

    // 等待服务端检测到流中断并落盘状态
    let mut interrupted = false;
    for _ in 0..40 {
        if let Ok((_path, meta)) = read_only_session_meta(&env)
            && meta["status"] == "interrupted"
        {
            interrupted = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(interrupted, "aborted upload should become interrupted");
    // 状态落盘与日志写入是两步，轮询等待日志落盘后再断言，避免时序抖动。
    let mut logged = false;
    for _ in 0..40 {
        let logs = read_system_logs(&env.logs)?;
        if has_log(&logs, "import.upload", "ABORTED") {
            logged = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(logged, "aborted upload should log ABORTED");
    // 缓存目录未被删除
    assert!(env.import_root().exists());
    Ok(())
}
