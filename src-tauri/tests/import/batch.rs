use crate::common::TempEnv;
use crate::common::build_zip_bytes;
use crate::common::connect_ws;
use crate::common::http_request_with_body;
use crate::common::recv_json;
use crate::common::request;
use anyhow::Context;
use serde_json::Value;
use serde_json::json;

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
        "/__plugin_api/import/upload?kind=zip&name=alpha.zip",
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
        "plugin.import.prepare",
        json!({ "staging_id": good_staging }),
    )
    .await?;
    assert_eq!(good_prepared["ok"], true);

    // 坏会话：目录里缺 index.html，prepare 成功但导入失败
    let bad_begin = http_request_with_body(
        port,
        "POST",
        Some(&host_host),
        "/__plugin_api/import/begin?name=plain",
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
        &format!("/__plugin_api/import/file?staging_id={bad_staging}&path=docs/readme.txt"),
        &[("Authorization", auth_header.as_str())],
        b"text",
    )
    .await?;
    assert_eq!(bad_put.status, 200);
    let bad_prepared = request(
        &mut host,
        3,
        &host_token,
        "plugin.import.prepare",
        json!({ "staging_id": bad_staging }),
    )
    .await?;
    assert_eq!(bad_prepared["ok"], true);

    let imported = request(
        &mut host,
        4,
        &host_token,
        "plugin.import.commit",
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
        "/__plugin_api/import/upload?kind=zip&name=alpha.zip",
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
        "plugin.import.prepare",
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
        "plugin.import.commit",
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
