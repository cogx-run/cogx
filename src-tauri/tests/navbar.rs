// 注入通道集成测试：覆盖导航栏默认规则、页面 ready 推送、即时开关、Weblet 内容包与事件订阅限制。

mod common;

use std::time::Duration;

use anyhow::Context;
use cogx_core::contract::FrameKind;
use common::TempEnv;
use common::WsStream;
use common::connect_ws;
use common::extract_bootstrap;
use common::fetch_plugin_token;
use common::has_log_record;
use common::http_request;
use common::plugin_host;
use common::read_startup_logs;
use common::recv_wire;
use common::request;
use common::send_request;
use serde_json::Value;
use serde_json::json;

const PLAIN_HTML: &str = r#"<!DOCTYPE html><html><head><title>Plain</title></head>
<body>plain</body></html>"#;

const NAV_HTML: &str = r#"<!DOCTYPE html><html><head><title>Nav</title>
<script id="cogx-meta" type="application/json">{"title":"Nav","navbar":true}</script>
</head><body>nav</body></html>"#;

const WEBLET_HTML: &str = r#"<!DOCTYPE html><html><head><title>Site</title>
<script id="cogx-meta" type="application/json">{"title":"Site","weblet":{"url":"https://example.com"}}</script>
<link rel="stylesheet" href="./site.css">
</head><body><div id="app"><img src="./img/logo.png"></div><script>window.__site = 1;</script></body></html>"#;

const BUILT_IN_HTML: &str = r#"<!DOCTYPE html><html><head><title>Clock</title>
<script id="cogx-meta" type="application/json">{"title":"Clock","defaultMode":"dock"}</script>
</head><body>clock</body></html>"#;

// 收到的注入推送帧：JSON 头里的 data 与原始载荷。
struct InjectPush {
    data: Value,
    payload: Vec<u8>,
}

// 在临时内置目录写入最小导航栏注入包。
fn write_navbar_package(env: &TempEnv) -> anyhow::Result<()> {
    let directory = env.built_in.join("_inject").join("navbar");
    std::fs::create_dir_all(&directory)?;
    std::fs::write(
        directory.join("index.html"),
        r#"<!DOCTYPE html><html><head><link rel="stylesheet" href="./navbar.css"></head><body data-cogx-shadow="open"><div class="cogx-navbar" data-cogx-navbar="true">nav</div><script src="./navbar.js"></script></body></html>"#,
    )?;
    std::fs::write(
        directory.join("navbar.css"),
        ".cogx-navbar { position: fixed; }",
    )?;
    std::fs::write(
        directory.join("navbar.js"),
        "ctx.onCleanup(function () {});",
    )?;
    Ok(())
}

// 读取工作区 plugins.json 条目数组。
fn read_store_entries(env: &TempEnv) -> anyhow::Result<Vec<Value>> {
    let path = env.workspace.join(".cogx").join("plugins.json");
    let raw = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

// 按插件标识从列表结果取视图。
fn find_plugin<'a>(plugins: &'a [Value], plugin_id: &str) -> anyhow::Result<&'a Value> {
    plugins
        .iter()
        .find(|item| item["plugin_id"] == plugin_id)
        .with_context(|| format!("plugin view missing: {plugin_id}"))
}

// 发送 internal.ready 并收集响应前的全部注入推送帧。
async fn ready_and_collect(
    ws: &mut WsStream,
    id: u64,
    token: &str,
    top: bool,
) -> anyhow::Result<(Value, Vec<InjectPush>)> {
    send_request(
        ws,
        id,
        token,
        "internal.ready",
        json!({ "top": top, "visible": top, "focused": top, "ready_state": "complete" }),
    )
    .await?;
    let mut pushes: Vec<InjectPush> = Vec::new();
    loop {
        let (kind, header, payload) = recv_wire(ws).await?;
        if kind == FrameKind::Push || header.get("event").is_some() {
            if header["event"] == "_cogx_inject" {
                pushes.push(InjectPush {
                    data: header["data"].clone(),
                    payload,
                });
            }
            continue;
        }
        if header.get("id").and_then(Value::as_u64) == Some(id) {
            return Ok((header, pushes));
        }
    }
}

// 等待插件连接上的注入推送，直到出现指定动作（commit 或 unmount）。
async fn recv_inject_until(
    ws: &mut WsStream,
    stop_action: &str,
) -> anyhow::Result<Vec<InjectPush>> {
    let mut pushes: Vec<InjectPush> = Vec::new();
    loop {
        let (kind, header, payload) = recv_wire(ws).await?;
        if kind == FrameKind::Push || header.get("event").is_some() {
            if header["event"] == "_cogx_inject" {
                let data = header["data"].clone();
                let is_stop = data["action"].as_str() == Some(stop_action);
                pushes.push(InjectPush { data, payload });
                if is_stop {
                    return Ok(pushes);
                }
            }
            continue;
        }
    }
}

// 按注入项筛选推送帧，校验一个完整包的结构并返回 (role, path, payload)。
fn package_entries(pushes: &[InjectPush], id: &str) -> Vec<(String, String, String, Value)> {
    let mut entries: Vec<(String, String, String, Value)> = Vec::new();
    for push in pushes {
        if push.data["id"] != id || push.data["action"] != "file" {
            continue;
        }
        let role = push.data["role"].as_str().unwrap_or("").to_string();
        let path = push.data["path"].as_str().unwrap_or("").to_string();
        let text = String::from_utf8_lossy(&push.payload).into_owned();
        entries.push((role, path, text, push.data.clone()));
    }
    entries
}

// 校验导航栏包：begin -> file（模板/样式/脚本）-> commit，脚本模式为 host。
fn assert_navbar_package(pushes: &[InjectPush]) -> anyhow::Result<()> {
    let actions: Vec<&str> = pushes
        .iter()
        .filter(|push| push.data["id"] == "navbar")
        .filter_map(|push| push.data["action"].as_str())
        .collect();
    assert_eq!(actions.first().copied(), Some("begin"));
    assert_eq!(actions.last().copied(), Some("commit"));
    let begin = pushes
        .iter()
        .find(|push| push.data["id"] == "navbar" && push.data["action"] == "begin")
        .context("navbar begin frame missing")?;
    assert_eq!(begin.data["shadow"], true);
    let entries = package_entries(pushes, "navbar");
    assert!(!entries.is_empty());
    let mut saw_template = false;
    let mut saw_style = false;
    let mut saw_script = false;
    for (role, _path, text, data) in &entries {
        match role.as_str() {
            "template" => {
                saw_template = true;
                assert!(text.contains("data-cogx-navbar"));
            }
            "style" => {
                saw_style = true;
                assert!(text.contains(".cogx-navbar"));
            }
            "script" => {
                saw_script = true;
                assert_eq!(data["script_mode"], "host");
                assert!(text.contains("ctx.onCleanup"));
            }
            other => return Err(anyhow::anyhow!("unexpected navbar role: {other}")),
        }
    }
    assert!(saw_template && saw_style && saw_script);
    Ok(())
}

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
        "plugin.set_navbar",
        json!({ "workspace_id": "w-00", "plugin_id": "local.nav", "navbar": false }),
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
        "plugin.set_navbar",
        json!({ "workspace_id": "w-00", "plugin_id": "local.nav", "navbar": true }),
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
        "plugin.set_navbar",
        json!({ "workspace_id": "w-00", "plugin_id": "local.plain", "navbar": true }),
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
        "plugin.set_navbar",
        json!({ "workspace_id": "w-00", "plugin_id": "local.site", "navbar": false }),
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
        "plugin.set_navbar",
        json!({ "workspace_id": "w-00", "plugin_id": "built-in.clock", "navbar": true }),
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

// 覆盖：同源子页面（top=false）不触发实例就绪、不推送注入包、不写启动日志，也不接收即时注入推送。
#[tokio::test]
async fn non_top_page_ready_is_ignored() -> anyhow::Result<()> {
    let env = TempEnv::create("navbar-non-top")?;
    env.set_open_on_startup(false)?;
    env.add_plugin("nav", NAV_HTML)?;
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
    let plugin_open = request(
        &mut host,
        2,
        &host_token,
        "plugin.open",
        json!({ "workspace_id": "w-00", "plugin_id": "local.nav" }),
    )
    .await?;
    assert_eq!(plugin_open["ok"], true);

    let nav_token = fetch_plugin_token(port, "nav").await?;
    let mut nav_ws = connect_ws(port, &host_host).await?;

    // 子页面 ready：只返回成功，不推送注入包，状态同步间隔为 0
    let (ready, pushes) = ready_and_collect(&mut nav_ws, 1, &nav_token, false).await?;
    assert_eq!(ready["ok"], true);
    assert_eq!(ready["result"]["state_sync_interval_ms"], 0);
    assert!(pushes.is_empty());
    // 子页面 page_ready 同样不写启动日志
    let page_ready = request(
        &mut nav_ws,
        2,
        &nav_token,
        "internal.page_ready",
        json!({ "top": false }),
    )
    .await?;
    assert_eq!(page_ready["ok"], true);
    let startup_logs = read_startup_logs(&env.logs)?;
    assert!(!has_log_record(
        &startup_logs,
        "local.nav",
        "cogx_api_ready"
    ));
    assert!(!has_log_record(&startup_logs, "local.nav", "page_ready"));

    // 顶层页面随后 ready：正常进入 ready 并收到导航栏注入包
    let (ready, pushes) = ready_and_collect(&mut nav_ws, 3, &nav_token, true).await?;
    assert_eq!(ready["ok"], true);
    assert_navbar_package(&pushes)?;
    let startup_logs = read_startup_logs(&env.logs)?;
    assert!(has_log_record(&startup_logs, "local.nav", "cogx_api_ready"));

    // 顶层 page_ready 才记录启动阶段
    let page_ready = request(
        &mut nav_ws,
        4,
        &nav_token,
        "internal.page_ready",
        json!({ "top": true }),
    )
    .await?;
    assert_eq!(page_ready["ok"], true);
    let startup_logs = read_startup_logs(&env.logs)?;
    assert!(has_log_record(&startup_logs, "local.nav", "page_ready"));

    // 另一条同源子页面连接只 ready 不进入顶层集合：导航栏开关推送只发给顶层连接
    let mut sub_ws = connect_ws(port, &host_host).await?;
    let (ready, pushes) = ready_and_collect(&mut sub_ws, 5, &nav_token, false).await?;
    assert_eq!(ready["ok"], true);
    assert!(pushes.is_empty());
    let disabled = request(
        &mut host,
        3,
        &host_token,
        "plugin.set_navbar",
        json!({ "workspace_id": "w-00", "plugin_id": "local.nav", "navbar": false }),
    )
    .await?;
    assert_eq!(disabled["result"]["plugin"]["navbar"], false);
    let pushes = recv_inject_until(&mut nav_ws, "unmount").await?;
    assert_eq!(pushes.len(), 1);
    let unexpected = tokio::time::timeout(Duration::from_millis(200), recv_wire(&mut sub_ws))
        .await
        .is_err();
    assert!(unexpected);
    Ok(())
}
