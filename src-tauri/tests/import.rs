// 源码导入集成测试：覆盖 HTTP 流式上传、暂存会话记录、解压准备、批量导入、剪贴板与失败日志。

mod common;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use cogx_core::import::ImportKind;
use cogx_core::import::create_session;
use cogx_core::time::now_unix_ms;
use common::TempEnv;
use common::build_zip_bytes;
use common::connect_ws;
use common::http_request_with_body;
use common::read_system_logs;
use common::recv_json;
use common::request;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

// 在系统日志里查找指定事件与结果是否出现。
fn has_log(records: &[Value], event: &str, result: &str) -> bool {
    let mut found = false;
    for record in records {
        if record["event"] == event && record["result"] == result {
            found = true;
            break;
        }
    }
    found
}

// 读取上传缓存区里唯一会话的 meta.json。
fn read_only_session_meta(env: &TempEnv) -> anyhow::Result<(PathBuf, Value)> {
    let import_root = env.import_root();
    let entries = fs::read_dir(&import_root)?;
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let meta_path = entry.path().join("meta.json");
        if !meta_path.is_file() {
            continue;
        }
        let meta: Value = serde_json::from_str(&fs::read_to_string(&meta_path)?)?;
        return Ok((meta_path, meta));
    }
    Err(anyhow::anyhow!("no import session meta found"))
}

// 覆盖：zip 经 HTTP 流式上传到缓存，prepare 解压并交付候选，批量导入落盘、收藏、记历史与日志。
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
        "/__cogxapi/import/upload?kind=zip&name=bundle.zip",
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
        "/__cogxapi/import/upload?kind=zip&name=bundle.zip",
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
        "plugin.prepare_staging",
        json!({ "staging_id": staging_id }),
    )
    .await?;
    assert_eq!(prepared["ok"], true);
    let candidates = prepared["result"]["candidates"]
        .as_array()
        .context("candidates missing")?;
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0]["original_name"], "alpha");
    assert_eq!(candidates[0]["plugin_name"], "alpha");
    assert_eq!(candidates[1]["original_name"], "beta");

    // 批量导入到工作区
    let imported = request(
        &mut host,
        3,
        &host_token,
        "plugin.import_staging",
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

    // 自动收藏且默认禁用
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
    assert_eq!(plugins[0]["favorited"], true);
    assert_eq!(plugins[0]["enabled"], false);

    // 日志：上传开始/完成、解压完成、导入成功
    let logs = read_system_logs(&env.logs)?;
    assert!(has_log(&logs, "import.upload", "STARTED"));
    assert!(has_log(&logs, "import.upload", "COMPLETED"));
    assert!(has_log(&logs, "import.extract", "COMPLETED"));
    assert!(has_log(&logs, "plugin.import", "IMPORTED"));
    Ok(())
}

// 覆盖：文件夹逐文件上传、缺 index.html 失败提示、剪贴板 HTML 按标题命名导入。
#[tokio::test]
async fn directory_clipboard_and_missing_index_flows() -> anyhow::Result<()> {
    let env = TempEnv::create("import-dir")?;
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

    // 文件夹上传：begin 拿 staging_id，再逐文件 PUT
    let begun = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__cogxapi/import/begin?name=bundle",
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
        &format!("/__cogxapi/import/file?staging_id={dir_staging}&path=sub/index.html"),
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
        &format!("/__cogxapi/import/file?staging_id={dir_staging}&path=sub/style.css"),
        &[("Authorization", auth_header.as_str())],
        b"body{}",
    )
    .await?;
    assert_eq!(put_css.status, 200);

    let prepared = request(
        &mut host,
        2,
        &host_token,
        "plugin.prepare_staging",
        json!({ "staging_id": dir_staging }),
    )
    .await?;
    assert_eq!(prepared["ok"], true);
    assert_eq!(prepared["result"]["candidates"][0]["original_name"], "sub");
    let imported = request(
        &mut host,
        3,
        &host_token,
        "plugin.import_staging",
        json!({ "workspace_id": "w-00", "staging_ids": [dir_staging] }),
    )
    .await?;
    assert_eq!(imported["result"]["outcomes"][0]["ok"], true);
    assert_eq!(
        fs::read_to_string(env.plugins.join("sub").join("style.css"))?,
        "body{}"
    );

    // 缺少 index.html：导入失败返回 INVALID_ARGUMENT 与明确说明
    let plain_begin = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__cogxapi/import/begin?name=plain",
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
        &format!("/__cogxapi/import/file?staging_id={plain_staging}&path=docs/readme.txt"),
        &[("Authorization", auth_header.as_str())],
        b"text",
    )
    .await?;
    assert_eq!(put_readme.status, 200);
    let plain_prepared = request(
        &mut host,
        4,
        &host_token,
        "plugin.prepare_staging",
        json!({ "staging_id": plain_staging }),
    )
    .await?;
    assert_eq!(plain_prepared["ok"], true);
    assert_eq!(plain_prepared["result"]["candidates"], json!([]));
    let plain_imported = request(
        &mut host,
        5,
        &host_token,
        "plugin.import_staging",
        json!({ "workspace_id": "w-00", "staging_ids": [plain_staging] }),
    )
    .await?;
    assert_eq!(plain_imported["ok"], true);
    let failed_outcome = &plain_imported["result"]["outcomes"][0];
    assert_eq!(failed_outcome["ok"], false);
    assert_eq!(failed_outcome["error_code"], "INVALID_ARGUMENT");
    assert!(
        failed_outcome["error_message"]
            .as_str()
            .unwrap_or("")
            .contains("no index.html detected")
    );
    let plain_meta_path = env.import_root().join(&plain_staging).join("meta.json");
    let plain_meta: Value = serde_json::from_str(&fs::read_to_string(&plain_meta_path)?)?;
    assert_eq!(plain_meta["status"], "import_failed");
    assert!(
        plain_meta["error"]
            .as_str()
            .unwrap_or("")
            .contains("no index.html")
    );

    // 剪贴板 HTML：未给名字时按 <title> 清洗命名并落成 index.html
    let clipboard_html = "<html><head><title>我的便签</title></head><body>note</body></html>";
    let clipboard = request(
        &mut host,
        6,
        &host_token,
        "plugin.import_clipboard",
        json!({ "workspace_id": "w-00", "html": clipboard_html }),
    )
    .await?;
    assert_eq!(clipboard["ok"], true);
    let outcome = &clipboard["result"]["outcome"];
    assert_eq!(outcome["ok"], true);
    assert_eq!(outcome["source_name"], "我的便签");
    assert_eq!(outcome["plugins"][0]["plugin_name"], "wo-de-bian-qian");
    assert_eq!(outcome["plugins"][0]["plugin_id"], "local.wo-de-bian-qian");
    assert_eq!(
        fs::read_to_string(env.plugins.join("wo-de-bian-qian").join("index.html"))?,
        clipboard_html
    );
    let clipboard_staging = outcome["staging_id"]
        .as_str()
        .context("clipboard staging id")?;
    let clipboard_meta: Value = serde_json::from_str(&fs::read_to_string(
        env.import_root().join(clipboard_staging).join("meta.json"),
    )?)?;
    assert_eq!(clipboard_meta["status"], "imported");
    assert_eq!(
        clipboard_meta["imports"][0]["plugins"][0]["plugin_name"],
        "wo-de-bian-qian"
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
    env.set_open_on_startup(false)?;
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
    env.set_open_on_startup(false)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let auth_header = format!("Bearer {host_token}");

    let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
    let request_text = format!(
        "POST /__cogxapi/import/upload?kind=zip&name=broken.zip HTTP/1.1\r\nHost: {host_host}\r\nAuthorization: {auth_header}\r\nContent-Length: 100000\r\nConnection: close\r\n\r\n"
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
    let logs = read_system_logs(&env.logs)?;
    assert!(has_log(&logs, "import.upload", "ABORTED"));
    // 缓存目录未被删除
    assert!(env.import_root().exists());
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
        "/__cogxapi/import/upload?kind=html&name=large.html",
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
        "/__cogxapi/import/upload?kind=zip&name=bundle.zip",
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
        "/__cogxapi/import/begin?name=bundle",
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
        "plugin/__cogxapi/x.txt",
        "a%2F..%2Fb.txt",
    ] {
        let response = http_request_with_body(
            port,
            "PUT",
            Some(&host_host),
            &format!("/__cogxapi/import/file?staging_id={staging_id}&path={bad_path}"),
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
        &format!("/__cogxapi/import/file?staging_id={staging_id}&path=ok/index.html"),
        &[("Authorization", auth_header.as_str())],
        b"<html>ok</html>",
    )
    .await?;
    assert_eq!(good.status, 200);
    Ok(())
}

// 覆盖：批量导入中一个会话失败不影响同批其他会话，结果逐项返回。
#[tokio::test]
async fn batch_import_isolates_failures_per_staging() -> anyhow::Result<()> {
    let env = TempEnv::create("import-batch-mixed")?;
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

    // 好会话：一个插件
    let good_bytes = build_zip_bytes(&[("alpha/index.html", b"<html>alpha</html>")])?;
    let good_upload = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__cogxapi/import/upload?kind=zip&name=alpha.zip",
        &[("Authorization", auth_header.as_str())],
        &good_bytes,
    )
    .await?;
    let good_body: Value = serde_json::from_str(&good_upload.body_text()?)?;
    let good_staging = good_body["staging_id"]
        .as_str()
        .context("good staging id")?
        .to_string();
    let good_prepared = request(
        &mut host,
        2,
        &host_token,
        "plugin.prepare_staging",
        json!({ "staging_id": good_staging }),
    )
    .await?;
    assert_eq!(good_prepared["ok"], true);

    // 坏会话：目录里缺 index.html，prepare 成功但导入失败
    let bad_begin = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__cogxapi/import/begin?name=plain",
        &[("Authorization", auth_header.as_str())],
        &[],
    )
    .await?;
    assert_eq!(bad_begin.status, 200);
    let bad_begin_body: Value = serde_json::from_str(&bad_begin.body_text()?)?;
    let bad_staging = bad_begin_body["staging_id"]
        .as_str()
        .context("bad staging id")?
        .to_string();
    let bad_put = http_request_with_body(
        port,
        "PUT",
        Some(&host_host),
        &format!("/__cogxapi/import/file?staging_id={bad_staging}&path=docs/readme.txt"),
        &[("Authorization", auth_header.as_str())],
        b"text",
    )
    .await?;
    assert_eq!(bad_put.status, 200);
    let bad_prepared = request(
        &mut host,
        3,
        &host_token,
        "plugin.prepare_staging",
        json!({ "staging_id": bad_staging }),
    )
    .await?;
    assert_eq!(bad_prepared["ok"], true);

    let imported = request(
        &mut host,
        4,
        &host_token,
        "plugin.import_staging",
        json!({
            "workspace_id": "w-00",
            "staging_ids": [good_staging, bad_staging]
        }),
    )
    .await?;
    assert_eq!(imported["ok"], true);
    let outcomes = imported["result"]["outcomes"]
        .as_array()
        .context("outcomes missing")?;
    assert_eq!(outcomes.len(), 2);
    assert_eq!(outcomes[0]["ok"], true);
    assert_eq!(outcomes[0]["plugins"][0]["plugin_id"], "local.alpha");
    assert_eq!(outcomes[1]["ok"], false);
    assert_eq!(outcomes[1]["error_code"], "INVALID_ARGUMENT");
    assert!(
        env.plugins.join("alpha").join("index.html").is_file(),
        "good staging should still be imported"
    );
    Ok(())
}

// 覆盖：导入推送包含进度事件与插件变化事件。
#[tokio::test]
async fn import_broadcasts_progress_and_plugin_changes() -> anyhow::Result<()> {
    let env = TempEnv::create("import-push")?;
    env.set_open_on_startup(false)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;
    let mut observer = connect_ws(port, &host_host).await?;
    let observer_init = request(&mut observer, 1, &host_token, "workspace.list", json!({})).await?;
    assert_eq!(observer_init["ok"], true);
    let opened = request(
        &mut host,
        1,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);

    let zip_bytes = build_zip_bytes(&[("alpha/index.html", b"<html>alpha</html>")])?;
    let uploaded = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__cogxapi/import/upload?kind=zip&name=alpha.zip",
        &[("Authorization", format!("Bearer {host_token}").as_str())],
        &zip_bytes,
    )
    .await?;
    let upload_body: Value = serde_json::from_str(&uploaded.body_text()?)?;
    let staging_id = upload_body["staging_id"]
        .as_str()
        .context("staging id missing")?
        .to_string();
    let prepared = request(
        &mut host,
        2,
        &host_token,
        "plugin.prepare_staging",
        json!({ "staging_id": staging_id }),
    )
    .await?;
    assert_eq!(prepared["ok"], true);

    // 观察者应收到进度推送（先清掉之前可能积压的插件变化推送）
    let mut saw_progress = false;
    for _ in 0..8 {
        let push = recv_json(&mut observer).await?;
        if push["event"] == "import-progress" {
            assert_eq!(push["data"]["phase"], "extracting");
            assert_eq!(push["data"]["staging_id"], staging_id);
            saw_progress = true;
            break;
        }
    }
    assert!(saw_progress, "observer should receive import-progress push");

    let imported = request(
        &mut host,
        3,
        &host_token,
        "plugin.import_staging",
        json!({ "workspace_id": "w-00", "staging_ids": [staging_id] }),
    )
    .await?;
    assert_eq!(imported["result"]["outcomes"][0]["ok"], true);
    let mut saw_import_progress = false;
    let mut saw_plugins_changed = false;
    for _ in 0..12 {
        let push = recv_json(&mut observer).await?;
        if push["event"] == "import-progress"
            && push["data"]["phase"] == "importing"
            && push["data"]["staging_id"] == staging_id
        {
            saw_import_progress = true;
        }
        if push["event"] == "plugins-changed" {
            assert_eq!(push["data"]["workspace_id"], "w-00");
            saw_plugins_changed = true;
        }
        if saw_import_progress && saw_plugins_changed {
            break;
        }
    }
    assert!(
        saw_import_progress,
        "observer should receive importing progress push"
    );
    assert!(
        saw_plugins_changed,
        "observer should receive plugins-changed push"
    );
    Ok(())
}
