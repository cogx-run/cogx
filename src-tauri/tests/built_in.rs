// 内置插件集成测试：覆盖默认可见/默认启用、直接打开、禁用持久化、添加到工作区状态与只读产品层行为。

mod common;

use anyhow::Context;
use common::TempEnv;
use common::connect_ws;
use common::http_request;
use common::request;
use serde_json::json;

const BUILT_IN_HTML: &str = r#"<!DOCTYPE html><html><head><title>Clock</title>
<script id="cogx-meta" type="application/json">{"title":"Clock","description":"内置时钟","defaultMode":"dock"}</script>
</head><body><div id="app">built-in clock body</div></body></html>"#;

// 读取工作区 plugins.json 数组，断言内置插件覆盖记录。
fn read_store_entries(env: &TempEnv) -> anyhow::Result<Vec<serde_json::Value>> {
    let path = env.workspace.join(".cogx").join("plugins.json");
    let raw = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

// 覆盖：内置插件在每个工作区默认出现且启用，可直接打开；禁用/添加到工作区按工作区写 plugins.json。
#[tokio::test]
async fn built_in_plugin_is_visible_enabled_and_manageable() -> anyhow::Result<()> {
    let env = TempEnv::create("built-in")?;
    env.disable_startup_plugins()?;
    env.add_built_in_plugin("clock", BUILT_IN_HTML)?;
    // 非插件文档目录没有 index.html，应被扫描器忽略
    std::fs::create_dir_all(env.built_in_plugins.join("built-in.docs"))?;
    std::fs::write(
        env.built_in_plugins.join("built-in.docs").join("readme.md"),
        b"# docs",
    )?;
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

    let listed = request(
        &mut host,
        2,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let plugins = listed["result"]["plugins"]
        .as_array()
        .context("plugin list")?;
    let clock = plugins
        .iter()
        .find(|item| item["plugin_id"] == "built-in.clock")
        .context("built-in plugin missing from list")?;
    assert_eq!(clock["source"], "built-in");
    assert_eq!(clock["installed"], true);
    assert!(clock["record"].is_null());
    assert_eq!(clock["meta"]["title"], "Clock");
    assert!(
        plugins
            .iter()
            .all(|item| item["plugin_id"] != "built-in.docs")
    );

    // 未添加到工作区也可直接打开内置插件，插件页面与引导数据经内置来源域名提供
    let opened_plugin = request(
        &mut host,
        3,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock" }),
    )
    .await?;
    assert_eq!(opened_plugin["ok"], true);
    assert!(opened_plugin["result"]["plugin"].is_object());
    let page = http_request(
        port,
        "GET",
        Some(&format!("clock.built-in.w-00.localhost:{port}")),
        "/",
        &[],
    )
    .await?;
    assert_eq!(page.status, 200);
    assert!(page.body_text()?.contains("built-in clock body"));
    let closed = request(
        &mut host,
        4,
        &host_token,
        "plugin.close",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock" }),
    )
    .await?;
    assert_eq!(closed["ok"], true);

    // 禁用写入 added=false/enabled=false 的覆盖记录，并拒绝打开
    let disabled = request(
        &mut host,
        5,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock", "enabled": false }),
    )
    .await?;
    assert_eq!(disabled["ok"], true);
    assert_eq!(disabled["result"]["plugin"]["record"]["enabled"], false);
    assert_eq!(disabled["result"]["plugin"]["record"]["added"], false);
    let entries = read_store_entries(&env)?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["source"], "built-in");
    assert_eq!(entries[0]["plugin_name"], "clock");
    assert_eq!(entries[0]["added"], false);
    assert_eq!(entries[0]["enabled"], false);
    let rejected = request(
        &mut host,
        6,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock" }),
    )
    .await?;
    assert_eq!(rejected["ok"], false);
    assert_eq!(rejected["error"]["code"], "NOT_SUPPORTED");

    // 添加到工作区默认启用，可显式禁用再启用，取消工作区添加时清理条目
    let added = request(
        &mut host,
        7,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock", "added": true }),
    )
    .await?;
    assert_eq!(added["ok"], true);
    assert_eq!(added["result"]["plugin"]["record"]["added"], true);
    assert_eq!(added["result"]["plugin"]["record"]["enabled"], true);
    let disabled_again = request(
        &mut host,
        8,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock", "enabled": false }),
    )
    .await?;
    assert_eq!(disabled_again["ok"], true);
    assert_eq!(
        disabled_again["result"]["plugin"]["record"]["enabled"],
        false
    );
    let enabled = request(
        &mut host,
        9,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock", "enabled": true }),
    )
    .await?;
    assert_eq!(enabled["ok"], true);
    assert_eq!(enabled["result"]["plugin"]["record"]["enabled"], true);
    let unadded = request(
        &mut host,
        10,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock", "added": false }),
    )
    .await?;
    assert_eq!(unadded["ok"], true);
    assert!(unadded["result"]["plugin"]["record"].is_null());
    assert!(read_store_entries(&env)?.is_empty());
    Ok(())
}
