// 插件克隆集成测试：覆盖追号、默认不含数据、勾选复制数据、不继承授权与配置、内置拒绝与打开副本。

mod common;

use anyhow::Context;
use common::TempEnv;
use common::connect_ws;
use common::http_request;
use common::request;
use serde_json::Value;
use serde_json::json;

const DEMO_HTML: &str = r#"<!DOCTYPE html><html><head><title>Demo</title>
<script id="cogx-meta" type="application/json">{"title":"Demo","description":"克隆测试","defaultMode":"dock"}</script>
</head><body><div id="app">demo body</div></body></html>"#;

const BUILT_IN_HTML: &str = r#"<!DOCTYPE html><html><head><title>Clock</title>
<script id="cogx-meta" type="application/json">{"title":"Clock","description":"内置时钟","defaultMode":"dock"}</script>
</head><body><div id="app">built-in clock body</div></body></html>"#;

// 读取工作区 plugins.json 数组，用于检查克隆登记结果。
fn read_store_entries(env: &TempEnv) -> anyhow::Result<Vec<Value>> {
    let path = env.workspace.join(".cogx").join("plugins.json");
    let raw = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

// 写入原插件的存储数据、授权记录与配置文件，用于验证克隆时的数据与隔离规则。
fn write_original_plugin_data(env: &TempEnv) -> anyhow::Result<()> {
    let cogx_dir = env.workspace.join(".cogx");
    let storage_dir = cogx_dir.join("storage").join("local.demo");
    std::fs::create_dir_all(&storage_dir)?;
    std::fs::write(storage_dir.join("notes.txt"), "original state")?;
    let auth_dir = cogx_dir.join("auth");
    std::fs::create_dir_all(&auth_dir)?;
    std::fs::write(
        auth_dir.join("local.demo.json"),
        r#"{"network":["api.example.com"],"quota_mb":512}"#,
    )?;
    let config_dir = cogx_dir.join("config");
    std::fs::create_dir_all(&config_dir)?;
    std::fs::write(config_dir.join("local.demo.json"), r#"{"minutes":25}"#)?;
    Ok(())
}

// 覆盖：默认克隆不复制数据、不继承授权与配置，新插件默认添加到工作区但禁用；勾选时复制数据，副本可启用打开。
#[tokio::test]
async fn clone_plugin_supports_optional_data_copy() -> anyhow::Result<()> {
    let env = TempEnv::create("clone")?;
    env.set_open_on_startup(false)?;
    env.add_plugin("demo", DEMO_HTML)?;
    write_original_plugin_data(&env)?;
    env.add_built_in_plugin("clock", BUILT_IN_HTML)?;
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

    // 缺省不传 copy_data 时按不复制数据克隆，默认添加到工作区且禁用
    let first = request(
        &mut host,
        2,
        &host_token,
        "plugin.clone",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo" }),
    )
    .await?;
    assert_eq!(first["ok"], true);
    let first_plugin = &first["result"]["plugin"];
    assert_eq!(first_plugin["plugin_id"], "local.demo-1");
    assert_eq!(first_plugin["plugin_name"], "demo-1");
    assert_eq!(first_plugin["source"], "local");
    assert_eq!(first_plugin["installed"], true);
    assert_eq!(first_plugin["record"]["added"], true);
    assert_eq!(first_plugin["record"]["enabled"], false);
    assert_eq!(
        std::fs::read_to_string(env.plugins.join("demo-1").join("index.html"))?,
        DEMO_HTML
    );
    assert!(
        !env.workspace
            .join(".cogx")
            .join("storage")
            .join("local.demo-1")
            .exists()
    );
    let entries = read_store_entries(&env)?;
    let record = entries
        .iter()
        .find(|item| item["plugin_name"] == "demo-1")
        .context("cloned plugin missing from plugins.json")?;
    assert_eq!(record["source"], "local");
    assert_eq!(record["added"], true);
    assert_eq!(record["enabled"], false);

    // 授权与配置不继承
    assert!(
        !env.workspace
            .join(".cogx")
            .join("auth")
            .join("local.demo-1.json")
            .exists()
    );
    assert!(
        !env.workspace
            .join(".cogx")
            .join("config")
            .join("local.demo-1.json")
            .exists()
    );
    let permission = request(
        &mut host,
        3,
        &host_token,
        "permission.detail",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo-1" }),
    )
    .await?;
    assert_eq!(
        permission["result"]["record"]["network"]
            .as_array()
            .map(|items| items.len()),
        Some(0)
    );
    assert_ne!(permission["result"]["record"]["quota_mb"], 512);

    // 勾选连同数据克隆时复制 storage 数据，继续追号
    let second = request(
        &mut host,
        4,
        &host_token,
        "plugin.clone",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo", "copy_data": true }),
    )
    .await?;
    assert_eq!(second["ok"], true);
    let second_plugin = &second["result"]["plugin"];
    assert_eq!(second_plugin["plugin_id"], "local.demo-2");
    assert_eq!(second_plugin["record"]["added"], true);
    assert_eq!(second_plugin["record"]["enabled"], false);
    assert_eq!(
        std::fs::read_to_string(
            env.workspace
                .join(".cogx")
                .join("storage")
                .join("local.demo-2")
                .join("notes.txt")
        )?,
        "original state"
    );
    assert!(
        !env.workspace
            .join(".cogx")
            .join("auth")
            .join("local.demo-2.json")
            .exists()
    );
    assert!(
        !env.workspace
            .join(".cogx")
            .join("config")
            .join("local.demo-2.json")
            .exists()
    );

    // 启用并打开副本：新插件域可访问自身的源码
    let enabled = request(
        &mut host,
        5,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo-2", "enabled": true }),
    )
    .await?;
    assert_eq!(enabled["ok"], true);
    assert_eq!(enabled["result"]["plugin"]["record"]["enabled"], true);
    let opened_plugin = request(
        &mut host,
        6,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": "local.demo-2" }),
    )
    .await?;
    assert_eq!(opened_plugin["ok"], true);
    assert!(opened_plugin["result"]["plugin"].is_object());
    let page = http_request(
        port,
        "GET",
        Some(&format!("demo-2.local.w-00.localhost:{port}")),
        "/",
        &[],
    )
    .await?;
    assert_eq!(page.status, 200);
    assert!(page.body_text()?.contains("demo body"));

    // 内置插件允许克隆为本地插件；未安装插件返回 NOT_FOUND
    let built_in = request(
        &mut host,
        7,
        &host_token,
        "plugin.clone",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock", "copy_data": true }),
    )
    .await?;
    assert_eq!(built_in["ok"], true);
    assert_eq!(built_in["result"]["plugin"]["plugin_id"], "local.clock-1");
    assert!(env.plugins.join("clock-1").exists());
    let missing = request(
        &mut host,
        8,
        &host_token,
        "plugin.clone",
        json!({ "workspace_id": "w-00", "plugin_id": "local.missing" }),
    )
    .await?;
    assert_eq!(missing["ok"], false);
    assert_eq!(missing["error"]["code"], "NOT_FOUND");
    Ok(())
}
