use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::request;
use anyhow::Context;
use serde_json::json;
use std::fs;

// 覆盖：宿主通过本地路径直接创建导入会话，复用 prepare/commit 管线把插件搬进工作区。
#[tokio::test]
async fn imports_from_local_path_without_http_upload() -> anyhow::Result<()> {
    let env = TempEnv::create("import-path")?;
    env.set_open_on_startup(false)?;
    let source = env.root.join("local-demo");
    fs::create_dir_all(source.join("assets"))?;
    fs::write(source.join("index.html"), "<html>local demo</html>")?;
    fs::write(source.join("assets").join("app.js"), "console.log(1);")?;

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

    let missing = env.root.join("missing.zip");
    let from_paths = request(
        &mut host,
        2,
        &host_token,
        "plugin.import.from_paths",
        json!({
            "paths": [
                source.to_string_lossy().to_string(),
                missing.to_string_lossy().to_string()
            ]
        }),
    )
    .await?;
    assert_eq!(from_paths["ok"], true, "{from_paths}");
    let outcomes = from_paths["result"]["outcomes"]
        .as_array()
        .context("outcomes array")?;
    assert_eq!(outcomes.len(), 2);
    assert_eq!(outcomes[0]["ok"], true);
    assert_eq!(outcomes[0]["path"], source.to_string_lossy().as_ref());
    let staging_id = outcomes[0]["staging_id"]
        .as_str()
        .context("staging id string")?
        .to_string();
    assert_eq!(outcomes[1]["ok"], false);
    assert_eq!(outcomes[1]["staging_id"], serde_json::Value::Null);
    assert_eq!(outcomes[1]["error_code"], "INVALID_ARGUMENT");
    assert!(outcomes[1]["error_message"].is_string());

    let prepared = request(
        &mut host,
        3,
        &host_token,
        "plugin.import.prepare",
        json!({ "staging_id": staging_id }),
    )
    .await?;
    assert_eq!(prepared["ok"], true, "{prepared}");
    assert_eq!(
        prepared["result"]["candidates"][0]["original_name"],
        "local-demo"
    );

    let imported = request(
        &mut host,
        4,
        &host_token,
        "plugin.import.commit",
        json!({ "workspace_id": "w-00", "staging_ids": [staging_id] }),
    )
    .await?;
    assert_eq!(imported["ok"], true, "{imported}");
    assert_eq!(imported["result"]["outcomes"][0]["ok"], true);
    assert_eq!(
        fs::read_to_string(env.plugins.join("local-demo").join("index.html"))?,
        "<html>local demo</html>"
    );

    // 空路径列表直接拒绝；超过上限的路径列表同样拒绝。
    let empty = request(
        &mut host,
        5,
        &host_token,
        "plugin.import.from_paths",
        json!({ "paths": [] }),
    )
    .await?;
    assert_eq!(empty["ok"], false);
    assert_eq!(empty["error"]["code"], "INVALID_ARGUMENT");
    let too_many: Vec<String> = (0..65)
        .map(|_| source.to_string_lossy().to_string())
        .collect();
    let over = request(
        &mut host,
        6,
        &host_token,
        "plugin.import.from_paths",
        json!({ "paths": too_many }),
    )
    .await?;
    assert_eq!(over["ok"], false);
    assert_eq!(over["error"]["code"], "INVALID_ARGUMENT");
    Ok(())
}
