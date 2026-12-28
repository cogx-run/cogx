// AI 助手文档接口集成测试：四份内置文档按固定顺序返回，原文不被改写。

mod common;
use anyhow::Context;
use common::TempEnv;
use common::connect_ws;
use common::request;
use serde_json::json;
use std::fs;

// 覆盖：helper.docs 返回 helper.md、cogx.md、plugin-api.md、theme.md 四份原文与文件名。
#[tokio::test]
async fn helper_docs_returns_bundled_markdown_in_order() -> anyhow::Result<()> {
    let env = TempEnv::create("helper-docs")?;
    env.set_open_on_startup(false)?;
    let docs_root = env.built_in.join("doc");
    fs::create_dir_all(&docs_root)?;
    let file_names = ["helper.md", "cogx.md", "plugin-api.md", "theme.md"];
    for file_name in file_names {
        fs::write(
            docs_root.join(file_name),
            format!("# {file_name}\n\nbody-{file_name}\n"),
        )?;
    }
    let (server, _windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host = format!("cogx.localhost:{port}");
    let token = env.host_token(port).await?;
    let mut ws = connect_ws(port, &host).await?;
    let response = request(&mut ws, 1, &token, "helper.docs", json!({})).await?;
    assert_eq!(response["ok"], true);
    let docs = response["result"]["docs"]
        .as_array()
        .context("helper docs array")?;
    assert_eq!(docs.len(), file_names.len());
    for (index, file_name) in file_names.iter().enumerate() {
        assert_eq!(docs[index]["file_name"], json!(file_name));
        assert_eq!(
            docs[index]["content"],
            json!(format!("# {file_name}\n\nbody-{file_name}\n"))
        );
    }
    Ok(())
}
