use super::BUILT_IN_HTML;
use super::NAV_HTML;
use super::PLAIN_HTML;
use super::WEBLET_HTML;
use super::assert_navbar_package;
use super::find_plugin;
use super::package_entries;
use super::read_store_entries;
use super::ready_and_collect;
use super::recv_inject_until;
use super::write_navbar_package;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::extract_bootstrap;
use crate::common::fetch_plugin_token;
use crate::common::http_request;
use crate::common::plugin_host;
use crate::common::request;
use anyhow::Context;
use serde_json::json;

// 覆盖：默认规则、页面 ready 推送、即时开关、Weblet 内容包、引导数据清理与事件订阅限制。
#[tokio::test]
async fn injections_follow_navbar_switch_and_weblet_content() -> anyhow::Result<()> {
    let env = TempEnv::create("navbar")?;
    env.set_open_on_startup(false)?;
    env.add_plugin("plain", PLAIN_HTML)?;
    env.add_plugin("nav", NAV_HTML)?;
    let site_dir = env.add_plugin("site", WEBLET_HTML)?;
    std::fs::create_dir_all(site_dir.join("img"))?;
    std::fs::write(site_dir.join("img").join("logo.png"), b"PNG")?;
    std::fs::write(site_dir.join("site.css"), ".app { color: red; }")?;
    env.add_built_in_plugin("clock", BUILT_IN_HTML)?;
    write_navbar_package(&env)?;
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
    assert_eq!(find_plugin(plugins, "local.plain")?["navbar"], false);
    assert_eq!(find_plugin(plugins, "local.nav")?["navbar"], true);
    // Weblet 即使 meta 未声明 navbar 也默认开启
    assert_eq!(find_plugin(plugins, "local.site")?["navbar"], true);

    // 打开一般插件，后续验证页面 ready 与即时开关推送
    for (index, plugin_id) in ["local.plain", "local.nav"].iter().enumerate() {
        let opened_plugin = request(
            &mut host,
            10 + index as u64,
            &host_token,
            "plugin.open",
            json!({ "workspace_id": "w-00", "plugin_id": plugin_id }),
        )
        .await?;
        assert_eq!(opened_plugin["ok"], true);
    }
    // 引导数据不再携带旧的导航栏与正文注入字段
    let nav_page = http_request(port, "GET", Some(&plugin_host(port, "nav")), "/", &[]).await?;
    let bootstrap = extract_bootstrap(&nav_page.body_text()?)?;
    assert!(bootstrap.get("navbar_enabled").is_none());
    assert!(bootstrap.get("weblet_body").is_none());

    let nav_token = fetch_plugin_token(port, "nav").await?;
    let plain_token = fetch_plugin_token(port, "plain").await?;
    let mut nav_ws = connect_ws(port, &host_host).await?;
    let mut plain_ws = connect_ws(port, &host_host).await?;

    // nav 默认开启：ready 后收到 navbar 注入包
    let (ready, pushes) = ready_and_collect(&mut nav_ws, 1, &nav_token, true).await?;
    assert_eq!(ready["ok"], true);
    assert_navbar_package(&pushes)?;
    // plain 默认关闭：ready 后不收到注入包
    let (ready, pushes) = ready_and_collect(&mut plain_ws, 1, &plain_token, true).await?;
    assert_eq!(ready["ok"], true);
    assert!(pushes.is_empty());

    // 内部保留事件不能订阅，也不能发送
    let denied = request(
        &mut nav_ws,
        2,
        &nav_token,
        "events.on",
        json!({ "id": 1, "events": ["_cogx_inject"] }),
    )
    .await?;
    assert_eq!(denied["ok"], false);
    assert_eq!(denied["error"]["code"], "INVALID_ARGUMENT");
    let denied_emit = request(
        &mut nav_ws,
        3,
        &nav_token,
        "events.emit",
        json!({ "event": "_cogx_inject", "data": { "action": "begin", "id": "navbar" } }),
    )
    .await?;
    assert_eq!(denied_emit["ok"], false);
    assert_eq!(denied_emit["error"]["code"], "INVALID_ARGUMENT");

    // 关闭导航栏：写入覆盖值并向运行中的连接即时推送 unmount
    let updated = request(
        &mut host,
        3,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.nav", "patch": { "navbar": false } }),
    )
    .await?;
    assert_eq!(updated["ok"], true);
    assert_eq!(updated["result"]["plugin"]["navbar"], false);
    let pushes = recv_inject_until(&mut nav_ws, "unmount").await?;
    assert_eq!(pushes.len(), 1);
    assert_eq!(pushes[0].data["action"], "unmount");
    assert_eq!(pushes[0].data["id"], "navbar");

    // 重新开启：即时挂载完整 navbar 包
    let enabled = request(
        &mut host,
        4,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.nav", "patch": { "navbar": true } }),
    )
    .await?;
    assert_eq!(enabled["result"]["plugin"]["navbar"], true);
    let pushes = recv_inject_until(&mut nav_ws, "commit").await?;
    assert_navbar_package(&pushes)?;
    let entries = read_store_entries(&env)?;
    let nav_entry = entries
        .iter()
        .find(|item| item["plugin_name"] == "nav")
        .context("nav entry missing")?;
    assert_eq!(nav_entry["navbar"], true);
    assert_eq!(nav_entry["enabled"], true);

    // 为默认关闭的一般插件开启导航栏：运行中的连接即时收到 navbar 包
    let plain_on = request(
        &mut host,
        5,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.plain", "patch": { "navbar": true } }),
    )
    .await?;
    assert_eq!(plain_on["result"]["plugin"]["navbar"], true);
    let pushes = recv_inject_until(&mut plain_ws, "commit").await?;
    assert_navbar_package(&pushes)?;

    // Weblet：打开后 ready 收到导航栏包与 weblet-content 内容包
    let opened_site = request(
        &mut host,
        6,
        &host_token,
        "plugin.open",
        json!({ "workspace_id": "w-00", "plugin_id": "local.site" }),
    )
    .await?;
    assert_eq!(opened_site["ok"], true);
    let site_token = fetch_plugin_token(port, "site").await?;
    let mut site_ws = connect_ws(port, &host_host).await?;
    let (ready, pushes) = ready_and_collect(&mut site_ws, 1, &site_token, true).await?;
    assert_eq!(ready["ok"], true);
    assert_navbar_package(&pushes)?;
    let content_actions: Vec<&str> = pushes
        .iter()
        .filter(|push| push.data["id"] == "weblet-content")
        .filter_map(|push| push.data["action"].as_str())
        .collect();
    assert_eq!(content_actions.first().copied(), Some("begin"));
    assert_eq!(content_actions.last().copied(), Some("commit"));
    let entries = package_entries(&pushes, "weblet-content");
    let mut saw_template = false;
    let mut saw_style = false;
    let mut saw_script = false;
    let mut saw_asset = false;
    for (role, path, text, data) in &entries {
        match role.as_str() {
            "template" => {
                saw_template = true;
                assert!(text.contains("cogx-asset://img/logo.png"));
                assert!(!text.contains("cogx-meta"));
            }
            "style" => {
                saw_style = true;
                assert_eq!(path, "site.css");
            }
            "script" => {
                saw_script = true;
                assert_eq!(data["script_mode"], "page");
                assert!(text.contains("window.__site = 1;"));
            }
            "asset" => {
                saw_asset = true;
                assert_eq!(path, "img/logo.png");
                assert_eq!(data["media_type"], "image/png");
                assert_eq!(text, "PNG");
            }
            other => return Err(anyhow::anyhow!("unexpected weblet role: {other}")),
        }
    }
    assert!(saw_template && saw_style && saw_script && saw_asset);

    // Weblet 可关闭默认开启的导航栏：只卸载 navbar，不影响插件内容包
    let weblet_off = request(
        &mut host,
        7,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.site", "patch": { "navbar": false } }),
    )
    .await?;
    assert_eq!(weblet_off["result"]["plugin"]["navbar"], false);
    let pushes = recv_inject_until(&mut site_ws, "unmount").await?;
    assert_eq!(pushes.len(), 1);
    assert_eq!(pushes[0].data["id"], "navbar");

    // 内置插件仅切导航栏时保持默认启用语义并写入覆盖条目
    let built_in = request(
        &mut host,
        8,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock", "patch": { "navbar": true } }),
    )
    .await?;
    assert_eq!(built_in["ok"], true);
    assert_eq!(built_in["result"]["plugin"]["navbar"], true);
    assert_eq!(built_in["result"]["plugin"]["enabled"], true);
    let entries = read_store_entries(&env)?;
    let clock_entry = entries
        .iter()
        .find(|item| item["plugin_name"] == "clock")
        .context("clock entry missing")?;
    assert_eq!(clock_entry["navbar"], true);
    assert_eq!(clock_entry["enabled"], true);
    assert_eq!(clock_entry["favorited"], false);
    Ok(())
}
