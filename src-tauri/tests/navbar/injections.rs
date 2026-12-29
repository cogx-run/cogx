use super::BUILT_IN_HTML;
use super::NAV_HTML;
use super::PLAIN_HTML;
use super::WEBLET_HTML;
use super::find_plugin;
use super::read_store_entries;
use super::ready_and_collect;
use super::recv_navbar_state;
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
    assert_eq!(
        find_plugin(plugins, "local.plain")?["meta"]["navbar"],
        false
    );
    assert_eq!(find_plugin(plugins, "local.nav")?["meta"]["navbar"], true);
    // Weblet 声明存在时前端按默认开启计算有效开关
    assert!(find_plugin(plugins, "local.site")?["meta"]["weblet"]["url"].is_string());

    // 打开一般插件，后续验证页面 ready 与即时开关推送
    for (index, plugin_id) in ["local.plain", "local.nav"].iter().enumerate() {
        let opened_plugin = request(
            &mut host,
            10 + index as u64,
            &host_token,
            "plugin.run",
            json!({ "workspace_id": "w-00", "plugin_id": plugin_id }),
        )
        .await?;
        assert_eq!(opened_plugin["ok"], true);
    }
    // 引导数据携带导航栏有效开关，不再携带旧的正文注入字段
    let nav_page = http_request(port, "GET", Some(&plugin_host(port, "nav")), "/", &[]).await?;
    let bootstrap = extract_bootstrap(&nav_page.body_text()?)?;
    assert_eq!(bootstrap["navbar_enabled"], true);
    assert!(bootstrap.get("weblet_body").is_none());

    let nav_token = fetch_plugin_token(port, "nav").await?;
    let plain_token = fetch_plugin_token(port, "plain").await?;
    let mut nav_ws = connect_ws(port, &host_host).await?;
    let mut plain_ws = connect_ws(port, &host_host).await?;

    // 未选择主题时不推送导航栏主题样式；结构由 plugin-api 自身挂载
    let (ready, pushes) = ready_and_collect(&mut nav_ws, 1, &nav_token, true).await?;
    assert_eq!(ready["ok"], true);
    assert_eq!(pushes, 0);
    let (ready, pushes) = ready_and_collect(&mut plain_ws, 1, &plain_token, true).await?;
    assert_eq!(ready["ok"], true);
    assert_eq!(pushes, 0);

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
        json!({ "event": "_cogx_inject", "data": { "target": "navbar-theme", "css": "body{}" } }),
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
        json!({ "workspace_id": "w-00", "plugin_id": "local.nav", "navbar": false }),
    )
    .await?;
    assert_eq!(updated["ok"], true);
    assert_eq!(updated["result"]["plugin"]["record"]["navbar"], false);
    let state = recv_navbar_state(&mut nav_ws).await?;
    assert_eq!(state["enabled"], false);

    // 重新开启：即时推送开关状态
    let enabled = request(
        &mut host,
        4,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.nav", "navbar": true }),
    )
    .await?;
    assert_eq!(enabled["result"]["plugin"]["record"]["navbar"], true);
    let state = recv_navbar_state(&mut nav_ws).await?;
    assert_eq!(state["enabled"], true);
    let entries = read_store_entries(&env)?;
    let nav_entry = entries
        .iter()
        .find(|item| item["plugin_name"] == "nav")
        .context("nav entry missing")?;
    assert_eq!(nav_entry["navbar"], true);
    assert_eq!(nav_entry["enabled"], true);

    // 为默认关闭的一般插件开启导航栏：运行中的连接即时收到导航栏样式包
    let plain_on = request(
        &mut host,
        5,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.plain", "navbar": true }),
    )
    .await?;
    assert_eq!(plain_on["result"]["plugin"]["record"]["navbar"], true);
    let state = recv_navbar_state(&mut plain_ws).await?;
    assert_eq!(state["enabled"], true);

    // Weblet：不再异步推送正文内容包，导航栏开关走内部事件
    let opened_site = request(
        &mut host,
        6,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": "local.site" }),
    )
    .await?;
    assert_eq!(opened_site["ok"], true);
    let site_token = fetch_plugin_token(port, "site").await?;
    let mut site_ws = connect_ws(port, &host_host).await?;
    let (ready, pushes) = ready_and_collect(&mut site_ws, 1, &site_token, true).await?;
    assert_eq!(ready["ok"], true);
    assert_eq!(pushes, 0);

    // Weblet 可关闭默认开启的导航栏
    let weblet_off = request(
        &mut host,
        7,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.site", "navbar": false }),
    )
    .await?;
    assert_eq!(weblet_off["result"]["plugin"]["record"]["navbar"], false);
    let state = recv_navbar_state(&mut site_ws).await?;
    assert_eq!(state["enabled"], false);

    // 内置插件仅切导航栏时保持默认启用语义并写入覆盖条目
    let built_in = request(
        &mut host,
        8,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock", "navbar": true }),
    )
    .await?;
    assert_eq!(built_in["ok"], true);
    assert_eq!(built_in["result"]["plugin"]["record"]["navbar"], true);
    assert_eq!(built_in["result"]["plugin"]["record"]["enabled"], true);
    let entries = read_store_entries(&env)?;
    let clock_entry = entries
        .iter()
        .find(|item| item["plugin_name"] == "clock")
        .context("clock entry missing")?;
    assert_eq!(clock_entry["navbar"], true);
    assert_eq!(clock_entry["enabled"], true);
    assert_eq!(clock_entry["added"], false);
    Ok(())
}

// 覆盖：主题已选择时，一般插件 ready 收到 `_cogx_inject`，Weblet 只走初始化同步注入、不接收异步样式帧。
#[tokio::test]
async fn weblet_skips_async_navbar_theme_injection() -> anyhow::Result<()> {
    let env = TempEnv::create("navbar-weblet")?;
    env.set_open_on_startup(false)?;
    env.add_plugin("nav", NAV_HTML)?;
    env.add_plugin("site", WEBLET_HTML)?;
    let theme_dir = env.workspace.join(".cogx").join("themes").join("demo");
    std::fs::create_dir_all(&theme_dir)?;
    std::fs::write(
        theme_dir.join("meta.json"),
        r#"{"title":"演示","ui":["*"],"style":{"common":["./common.css"],"navbar":"./navbar.css"}}"#,
    )?;
    std::fs::write(theme_dir.join("common.css"), ":root{--background:#ffffff;}")?;
    std::fs::write(
        theme_dir.join("navbar.css"),
        "[data-cogx-navbar-capsule]{background:#ffffff;}",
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
    let themed = request(
        &mut host,
        2,
        &host_token,
        "theme.select",
        json!({ "workspace_id": "w-00", "theme": "local.demo" }),
    )
    .await?;
    assert_eq!(themed["ok"], true, "{themed}");
    for (index, plugin_id) in ["local.nav", "local.site"].iter().enumerate() {
        let opened_plugin = request(
            &mut host,
            10 + index as u64,
            &host_token,
            "plugin.run",
            json!({ "workspace_id": "w-00", "plugin_id": plugin_id }),
        )
        .await?;
        assert_eq!(opened_plugin["ok"], true);
    }

    let nav_token = fetch_plugin_token(port, "nav").await?;
    let site_token = fetch_plugin_token(port, "site").await?;
    let mut nav_ws = connect_ws(port, &host_host).await?;
    let mut site_ws = connect_ws(port, &host_host).await?;
    let (ready, nav_pushes) = ready_and_collect(&mut nav_ws, 1, &nav_token, true).await?;
    assert_eq!(ready["ok"], true);
    assert_eq!(nav_pushes, 1);
    let (ready, site_pushes) = ready_and_collect(&mut site_ws, 1, &site_token, true).await?;
    assert_eq!(ready["ok"], true);
    assert_eq!(site_pushes, 0);

    // Weblet 的开关切换仍即时推送 `_cogx_navbar`。
    let weblet_off = request(
        &mut host,
        20,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.site", "navbar": false }),
    )
    .await?;
    assert_eq!(weblet_off["ok"], true);
    let state = recv_navbar_state(&mut site_ws).await?;
    assert_eq!(state["enabled"], false);
    Ok(())
}
