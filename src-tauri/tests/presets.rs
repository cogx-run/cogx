// 分屏预设与程序坞集成测试：覆盖预设校验、打开、批量等 ready、占位确认重启保留令牌与 dock.json 持久化。

mod common;

use anyhow::Context;
use cogx_tauri::window::WindowRequest;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::request;
use common::wait_for_window_request;
use serde_json::Value;
use serde_json::json;

const ALPHA_HTML: &str = r#"<!DOCTYPE html><html><head><title>Alpha</title>
<script id="cogx-meta" type="application/json">{"title":"Alpha","defaultMode":"dock"}</script>
</head><body>alpha</body></html>"#;

const BETA_HTML: &str = r#"<!DOCTYPE html><html><head><title>Beta</title>
<script id="cogx-meta" type="application/json">{"title":"Beta","defaultMode":"dock"}</script>
</head><body>beta</body></html>"#;

const WEBLET_HTML: &str = r#"<!DOCTYPE html><html><head><title>Site</title>
<script id="cogx-meta" type="application/json">{"title":"Site","weblet":{"url":"https://example.com/"}}</script>
</head><body>site</body></html>"#;

// 添加到工作区并启用测试插件，使其可以被预设启动。
async fn favorite_and_enable(
    host: &mut common::WsStream,
    host_token: &str,
    base_id: u64,
    plugin_id: &str,
) -> anyhow::Result<()> {
    let added = request(
        host,
        base_id,
        host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "added": true }),
    )
    .await?;
    assert_eq!(added["ok"], true);
    let enabled = request(
        host,
        base_id + 1,
        host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "enabled": true }),
    )
    .await?;
    assert_eq!(enabled["ok"], true);
    Ok(())
}

// 在运行实例列表中查找指定插件的实例。
fn find_instance(instances: &Value, plugin_id: &str) -> anyhow::Result<Value> {
    instances
        .as_array()
        .context("instances array")?
        .iter()
        .find(|item| item["plugin_id"] == plugin_id)
        .cloned()
        .with_context(|| format!("instance missing: {plugin_id}"))
}

// 查询工作区当前运行实例列表。
async fn running_instances(
    host: &mut common::WsStream,
    host_token: &str,
    request_id: u64,
) -> anyhow::Result<Value> {
    let response = request(
        host,
        request_id,
        host_token,
        "plugin.instances.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    Ok(response["result"]["instances"].clone())
}

// 覆盖：预设校验、打开嵌入、普通槽等 ready 后启动 Solo 槽、占位重启保留令牌与删除。
#[tokio::test]
async fn preset_lifecycle_slots_batch_and_reopen() -> anyhow::Result<()> {
    let env = TempEnv::create("presets-flow")?;
    env.set_open_on_startup(false)?;
    env.write_plugin_source("alpha", ALPHA_HTML)?;
    env.write_plugin_source("beta", BETA_HTML)?;
    env.write_plugin_source("site", WEBLET_HTML)?;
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
    favorite_and_enable(&mut host, &host_token, 2, "local.alpha").await?;
    favorite_and_enable(&mut host, &host_token, 4, "local.beta").await?;

    // Weblet 只能进 Solo 槽
    let weblet_in_panel = request(
        &mut host,
        6,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "bad",
                "mode": "dock",
                "layout": "two",
                "panel_slots": ["local.site", null],
                "solo_slots": []
            }
        }),
    )
    .await?;
    assert_eq!(weblet_in_panel["ok"], false);
    assert_eq!(weblet_in_panel["error"]["code"], "INVALID_ARGUMENT");

    // 同一预设内插件不得重复
    let duplicated = request(
        &mut host,
        7,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "bad",
                "mode": "dock",
                "layout": "two",
                "panel_slots": ["local.alpha", null],
                "solo_slots": ["local.alpha"]
            }
        }),
    )
    .await?;
    assert_eq!(duplicated["ok"], false);
    assert_eq!(duplicated["error"]["code"], "INVALID_ARGUMENT");

    // 普通槽数量必须与布局匹配
    let wrong_slots = request(
        &mut host,
        8,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "bad",
                "mode": "dock",
                "layout": "four",
                "panel_slots": ["local.alpha", null],
                "solo_slots": []
            }
        }),
    )
    .await?;
    assert_eq!(wrong_slots["ok"], false);
    assert_eq!(wrong_slots["error"]["code"], "INVALID_ARGUMENT");

    // 新建预设：普通槽 alpha，Solo 槽 beta
    let saved = request(
        &mut host,
        9,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "办公",
                "mode": "dock",
                "layout": "two",
                "panel_slots": ["local.alpha", null],
                "solo_slots": ["local.beta"]
            }
        }),
    )
    .await?;
    assert_eq!(saved["ok"], true);
    assert_eq!(saved["result"]["preset"]["preset_id"], "p-00");
    assert_eq!(saved["result"]["preset"]["running"], false);
    assert_eq!(saved["result"]["preset"]["running_place"], Value::Null);

    let listed = request(
        &mut host,
        10,
        &host_token,
        "preset.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(
        listed["result"]["presets"].as_array().map(Vec::len),
        Some(1)
    );

    // 打开嵌入预设：先启动普通槽 alpha
    let opened_preset = request(
        &mut host,
        11,
        &host_token,
        "preset.run",
        json!({ "workspace_id": "w-00", "preset_id": "p-00" }),
    )
    .await?;
    assert_eq!(opened_preset["ok"], true);
    assert_eq!(opened_preset["result"]["preset"]["running"], true);
    assert_eq!(
        opened_preset["result"]["preset"]["running_place"],
        "embedded"
    );

    let instances = running_instances(&mut host, &host_token, 12).await?;
    let alpha = find_instance(&instances, "local.alpha")?;
    assert_eq!(alpha["mode"], "dock");
    assert_eq!(alpha["preset_id"], "p-00");
    assert!(find_instance(&instances, "local.beta").is_err());

    // alpha 完成 window.cogx ready 后才启动 Solo 槽 beta
    let alpha_token = fetch_plugin_token(port, "alpha").await?;
    let mut alpha_ws = connect_ws(port, &host_host).await?;
    let alpha_ready = request(&mut alpha_ws, 1, &alpha_token, "internal.ready", json!({})).await?;
    assert_eq!(alpha_ready["ok"], true);
    let instances = running_instances(&mut host, &host_token, 13).await?;
    let beta = find_instance(&instances, "local.beta")?;
    assert_eq!(beta["mode"], "solo");
    assert_eq!(beta["preset_id"], "p-00");
    let beta_token_before = fetch_plugin_token(port, "beta").await?;

    // 第二个嵌入预设包含已在别处运行的 beta：启动时不抢占、不重复启动
    let second = request(
        &mut host,
        14,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "第二套",
                "mode": "dock",
                "layout": "two",
                "panel_slots": ["local.beta", null],
                "solo_slots": []
            }
        }),
    )
    .await?;
    assert_eq!(second["result"]["preset"]["preset_id"], "p-01");
    let opened_second = request(
        &mut host,
        15,
        &host_token,
        "preset.run",
        json!({ "workspace_id": "w-00", "preset_id": "p-01" }),
    )
    .await?;
    assert_eq!(opened_second["ok"], true);
    let instances = running_instances(&mut host, &host_token, 16).await?;
    let beta = find_instance(&instances, "local.beta")?;
    assert_eq!(beta["mode"], "solo");
    assert_eq!(beta["preset_id"], "p-00");

    // 占位页【在此处重新打开】：确认后保留原令牌并切换到新槽位 Dock 形态
    let reopened = request(
        &mut host,
        17,
        &host_token,
        "preset.reopen_slot",
        json!({ "workspace_id": "w-00", "preset_id": "p-01", "plugin_id": "local.beta" }),
    )
    .await?;
    assert_eq!(reopened["ok"], true);
    let instances = running_instances(&mut host, &host_token, 18).await?;
    let beta = find_instance(&instances, "local.beta")?;
    assert_eq!(beta["mode"], "dock");
    assert_eq!(beta["preset_id"], "p-01");
    let beta_token_after = fetch_plugin_token(port, "beta").await?;
    assert_eq!(beta_token_before, beta_token_after);

    // 删除预设后清空插件的预设归属，插件实例继续运行
    let deleted = request(
        &mut host,
        19,
        &host_token,
        "preset.delete",
        json!({ "workspace_id": "w-00", "preset_id": "p-01" }),
    )
    .await?;
    assert_eq!(deleted["result"]["removed"], true);
    let instances = running_instances(&mut host, &host_token, 20).await?;
    let beta = find_instance(&instances, "local.beta")?;
    assert_eq!(beta["preset_id"], Value::Null);
    Ok(())
}

// 覆盖：程序坞配置默认值、保存时过滤非法与重复排序项并写入 dock.json。
#[tokio::test]
async fn dock_config_sanitizes_and_persists() -> anyhow::Result<()> {
    let env = TempEnv::create("dock-config")?;
    env.set_open_on_startup(false)?;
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

    let default_dock = request(
        &mut host,
        2,
        &host_token,
        "dock.get",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(default_dock["result"]["dock"]["detached"], false);
    assert_eq!(default_dock["result"]["dock"]["edge"], "left");
    assert_eq!(default_dock["result"]["dock"]["transparent"], true);
    assert_eq!(default_dock["result"]["dock"]["titlebar"], false);
    assert_eq!(
        default_dock["result"]["dock"]["items"]
            .as_array()
            .map(Vec::len),
        Some(0)
    );

    let saved = request(
        &mut host,
        3,
        &host_token,
        "dock.save",
        json!({
            "workspace_id": "w-00",
            "dock": {
                "detached": false,
                "edge": "left",
                "items": [
                    { "kind": "preset", "id": "p-00" },
                    { "kind": "plugin", "id": "local.alpha" },
                    { "kind": "plugin", "id": "bad id" },
                    { "kind": "preset", "id": "p-00" }
                ]
            }
        }),
    )
    .await?;
    assert_eq!(saved["ok"], true);
    let items = saved["result"]["dock"]["items"]
        .as_array()
        .context("dock items")?;
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["kind"], "preset");
    assert_eq!(items[0]["id"], "p-00");
    assert_eq!(items[1]["id"], "local.alpha");

    let raw = std::fs::read_to_string(env.workspace.join(".cogx").join("dock.json"))?;
    let persisted: Value = serde_json::from_str(&raw)?;
    assert_eq!(persisted["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(persisted["detached"], false);

    let detached = request(
        &mut host,
        4,
        &host_token,
        "dock.save",
        json!({
            "workspace_id": "w-00",
            "dock": {
                "detached": true,
                "edge": "left",
                "items": persisted["items"]
            }
        }),
    )
    .await?;
    assert_eq!(detached["ok"], true);
    assert_eq!(detached["result"]["dock"]["detached"], true);
    let raw = std::fs::read_to_string(env.workspace.join(".cogx").join("dock.json"))?;
    let persisted: Value = serde_json::from_str(&raw)?;
    assert_eq!(persisted["detached"], true);

    let appearance = request(
        &mut host,
        5,
        &host_token,
        "dock.save",
        json!({
            "workspace_id": "w-00",
            "dock": {
                "detached": true,
                "edge": "left",
                "items": persisted["items"],
                "transparent": false,
                "titlebar": true
            }
        }),
    )
    .await?;
    assert_eq!(appearance["ok"], true);
    assert_eq!(appearance["result"]["dock"]["transparent"], false);
    assert_eq!(appearance["result"]["dock"]["titlebar"], true);
    let raw = std::fs::read_to_string(env.workspace.join(".cogx").join("dock.json"))?;
    let persisted: Value = serde_json::from_str(&raw)?;
    assert_eq!(persisted["transparent"], false);
    assert_eq!(persisted["titlebar"], true);
    Ok(())
}

// 覆盖：主窗未打开时先拆出独立坞再停靠回侧栏，依次关闭独立坞并请求打开工作区主窗。
#[tokio::test]
async fn dock_attach_closes_dock_window_and_opens_workspace() -> anyhow::Result<()> {
    let env = TempEnv::create("dock-attach-order")?;
    env.set_open_on_startup(false)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let detached = request(
        &mut host,
        1,
        &host_token,
        "dock.save",
        json!({ "workspace_id": "w-00", "dock": { "detached": true, "edge": "left", "items": [] } }),
    )
    .await?;
    assert_eq!(detached["ok"], true);
    let open_dock = wait_for_window_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenDock { .. })
    })
    .await?;
    assert!(open_dock.is_some());

    let attached = request(
        &mut host,
        2,
        &host_token,
        "dock.save",
        json!({ "workspace_id": "w-00", "dock": { "detached": false, "edge": "left", "items": [] } }),
    )
    .await?;
    assert_eq!(attached["ok"], true);
    let first = wait_for_window_request(&mut windows, |request| {
        matches!(
            request,
            WindowRequest::OpenWorkspace { .. } | WindowRequest::CloseDock { .. }
        )
    })
    .await?;
    assert!(matches!(first, Some(WindowRequest::CloseDock { .. })));
    let second = wait_for_window_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenWorkspace { .. })
    })
    .await?;
    assert!(matches!(second, Some(WindowRequest::OpenWorkspace { .. })));
    Ok(())
}

// 查询工作区当前标签页列表。
async fn workspace_tabs(
    host: &mut common::WsStream,
    host_token: &str,
    request_id: u64,
) -> anyhow::Result<Value> {
    let response = request(
        host,
        request_id,
        host_token,
        "workspace.tabs.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    Ok(response["result"]["tabs"].clone())
}

// 判断标签列表里是否存在指定插件标签。
fn has_plugin_tab(tabs: &Value, plugin_id: &str) -> anyhow::Result<bool> {
    let tab_id = format!("plugin:{plugin_id}");
    Ok(tabs
        .as_array()
        .context("tabs array")?
        .iter()
        .any(|tab| tab["tab_id"] == tab_id.as_str()))
}

// 判断标签列表里是否存在指定分屏预设标签。
fn has_preset_tab(tabs: &Value, preset_id: &str) -> anyhow::Result<bool> {
    let tab_id = format!("preset:{preset_id}");
    Ok(tabs
        .as_array()
        .context("tabs array")?
        .iter()
        .any(|tab| tab["tab_id"] == tab_id.as_str()))
}

// 模拟插件页面完成 window.cogx ready 握手，推进批量启动队列。
async fn mark_plugin_ready(port: u16, host_host: &str, plugin_name: &str) -> anyhow::Result<()> {
    let token = fetch_plugin_token(port, plugin_name).await?;
    let mut plugin_ws = connect_ws(port, host_host).await?;
    let ready = request(&mut plugin_ws, 1, &token, "internal.ready", json!({})).await?;
    assert_eq!(ready["ok"], true);
    Ok(())
}

// 覆盖：分屏预设 dock↔solo 互切时只保留一个承载位置，插件重新启动；原地重开刷新启动代次。
#[tokio::test]
async fn preset_mode_switch_keeps_single_place_and_reopen_restarts() -> anyhow::Result<()> {
    let env = TempEnv::create("preset-mode-switch")?;
    env.set_open_on_startup(false)?;
    env.write_plugin_source("alpha", ALPHA_HTML)?;
    env.write_plugin_source("beta", BETA_HTML)?;
    let (server, mut windows) = env.start_with_windows(1).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    request(
        &mut host,
        1,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    favorite_and_enable(&mut host, &host_token, 2, "local.alpha").await?;
    favorite_and_enable(&mut host, &host_token, 4, "local.beta").await?;
    let saved = request(
        &mut host,
        6,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "双屏",
                "mode": "dock",
                "layout": "two",
                "panel_slots": ["local.alpha", "local.beta"],
                "solo_slots": []
            }
        }),
    )
    .await?;
    assert_eq!(saved["ok"], true);

    // 以 dock 模式运行：出现嵌入预设标签，alpha ready 后依次启动 beta。
    let dock = request(
        &mut host,
        7,
        &host_token,
        "preset.run",
        json!({ "workspace_id": "w-00", "preset_id": "p-00", "mode": "dock" }),
    )
    .await?;
    assert_eq!(dock["ok"], true);
    let tabs = workspace_tabs(&mut host, &host_token, 8).await?;
    assert!(has_preset_tab(&tabs, "p-00")?);
    let launch_dock = {
        let instances = running_instances(&mut host, &host_token, 9).await?;
        let alpha = find_instance(&instances, "local.alpha")?;
        assert_eq!(alpha["mode"], "dock");
        assert_eq!(alpha["preset_id"], "p-00");
        let launch_id = alpha["launch_id"].as_u64().context("launch_id")?;
        mark_plugin_ready(port, &host_host, "alpha").await?;
        launch_id
    };
    let instances = running_instances(&mut host, &host_token, 10).await?;
    let beta = find_instance(&instances, "local.beta")?;
    assert_eq!(beta["preset_id"], "p-00");
    mark_plugin_ready(port, &host_host, "beta").await?;

    // 以 solo 模式运行：嵌入预设标签移除，发出 OpenPresets，插件在新预设窗内重启。
    let solo = request(
        &mut host,
        11,
        &host_token,
        "preset.run",
        json!({ "workspace_id": "w-00", "preset_id": "p-00", "mode": "solo" }),
    )
    .await?;
    assert_eq!(solo["ok"], true);
    let tabs = workspace_tabs(&mut host, &host_token, 12).await?;
    assert!(!has_preset_tab(&tabs, "p-00")?);
    let opened = wait_for_window_request(&mut windows, |request| {
        matches!(request, WindowRequest::OpenPresets { .. })
    })
    .await?;
    assert!(opened.is_some());
    let launch_solo = {
        let instances = running_instances(&mut host, &host_token, 13).await?;
        let alpha = find_instance(&instances, "local.alpha")?;
        assert_eq!(alpha["mode"], "dock");
        assert_eq!(alpha["preset_id"], "p-00");
        let launch_id = alpha["launch_id"].as_u64().context("launch_id")?;
        assert!(launch_id > launch_dock);
        mark_plugin_ready(port, &host_host, "alpha").await?;
        launch_id
    };
    let instances = running_instances(&mut host, &host_token, 14).await?;
    assert!(find_instance(&instances, "local.beta").is_ok());
    mark_plugin_ready(port, &host_host, "beta").await?;

    // 再切回 dock：发出 ClosePresets，嵌入预设标签恢复，插件重新在嵌入位置启动。
    let dock_again = request(
        &mut host,
        15,
        &host_token,
        "preset.run",
        json!({ "workspace_id": "w-00", "preset_id": "p-00", "mode": "dock" }),
    )
    .await?;
    assert_eq!(dock_again["ok"], true);
    let closed = wait_for_window_request(&mut windows, |request| {
        matches!(request, WindowRequest::ClosePresets { .. })
    })
    .await?;
    assert!(closed.is_some());
    let tabs = workspace_tabs(&mut host, &host_token, 16).await?;
    assert!(has_preset_tab(&tabs, "p-00")?);
    let launch_before_reopen = {
        let instances = running_instances(&mut host, &host_token, 17).await?;
        let alpha = find_instance(&instances, "local.alpha")?;
        assert_eq!(alpha["preset_id"], "p-00");
        let launch_id = alpha["launch_id"].as_u64().context("launch_id")?;
        assert!(launch_id > launch_solo);
        mark_plugin_ready(port, &host_host, "alpha").await?;
        let instances = running_instances(&mut host, &host_token, 18).await?;
        assert!(find_instance(&instances, "local.beta").is_ok());
        mark_plugin_ready(port, &host_host, "beta").await?;
        let instances = running_instances(&mut host, &host_token, 19).await?;
        let alpha = find_instance(&instances, "local.alpha")?;
        assert_eq!(alpha["launch_id"].as_u64().context("launch_id")?, launch_id);
        launch_id
    };

    // 已启动插件点【在此处重新打开】：原地重启并递增启动代次。
    let reopened = request(
        &mut host,
        20,
        &host_token,
        "preset.reopen_slot",
        json!({ "workspace_id": "w-00", "preset_id": "p-00", "plugin_id": "local.alpha" }),
    )
    .await?;
    assert_eq!(reopened["ok"], true);
    let instances = running_instances(&mut host, &host_token, 21).await?;
    let alpha = find_instance(&instances, "local.alpha")?;
    assert_eq!(alpha["preset_id"], "p-00");
    assert!(alpha["launch_id"].as_u64().context("launch_id")? > launch_before_reopen);
    mark_plugin_ready(port, &host_host, "alpha").await?;
    Ok(())
}

// 覆盖：形态切换只保留一个展示面，预设重开与原地重启保留令牌并更新启动代次。
#[tokio::test]
async fn plugin_mode_switch_and_restart_keep_single_presentation() -> anyhow::Result<()> {
    let env = TempEnv::create("plugin-mode-switch")?;
    env.set_open_on_startup(false)?;
    env.write_plugin_source("alpha", ALPHA_HTML)?;
    let server = env.start().await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    request(
        &mut host,
        1,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    favorite_and_enable(&mut host, &host_token, 2, "local.alpha").await?;

    // Dock 启动：生成工作区插件标签。
    let dock = request(
        &mut host,
        4,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "mode": "dock" }),
    )
    .await?;
    assert_eq!(dock["ok"], true);
    let tabs = workspace_tabs(&mut host, &host_token, 5).await?;
    assert!(has_plugin_tab(&tabs, "local.alpha")?);

    // 切到 Solo：保留令牌、更新启动代次，旧 Dock 标签移除。
    let token_before = fetch_plugin_token(port, "alpha").await?;
    let solo = request(
        &mut host,
        6,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "mode": "solo" }),
    )
    .await?;
    assert_eq!(solo["ok"], true);
    let instances = running_instances(&mut host, &host_token, 7).await?;
    let alpha = find_instance(&instances, "local.alpha")?;
    assert_eq!(alpha["mode"], "solo");
    let launch_after_solo = alpha["launch_id"].as_u64().context("launch_id")?;
    let tabs = workspace_tabs(&mut host, &host_token, 8).await?;
    assert!(!has_plugin_tab(&tabs, "local.alpha")?);
    assert_eq!(fetch_plugin_token(port, "alpha").await?, token_before);

    // 切回 Dock：重新出现插件标签，启动代次继续递增。
    let dock_again = request(
        &mut host,
        9,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "mode": "dock" }),
    )
    .await?;
    assert_eq!(dock_again["ok"], true);
    let instances = running_instances(&mut host, &host_token, 10).await?;
    let alpha = find_instance(&instances, "local.alpha")?;
    assert_eq!(alpha["mode"], "dock");
    assert!(alpha["launch_id"].as_u64().context("launch_id")? > launch_after_solo);
    let tabs = workspace_tabs(&mut host, &host_token, 11).await?;
    assert!(has_plugin_tab(&tabs, "local.alpha")?);

    // 保存并运行预设，把正在 Dock 标签运行的插件重开到预设普通槽。
    let saved = request(
        &mut host,
        12,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "办公",
                "mode": "dock",
                "layout": "two",
                "panel_slots": ["local.alpha", null],
                "solo_slots": []
            }
        }),
    )
    .await?;
    assert_eq!(saved["ok"], true);
    let preset_id = saved["result"]["preset"]["preset_id"]
        .as_str()
        .context("preset id")?
        .to_string();
    let opened = request(
        &mut host,
        13,
        &host_token,
        "preset.run",
        json!({ "workspace_id": "w-00", "preset_id": preset_id }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    let reopened = request(
        &mut host,
        14,
        &host_token,
        "preset.reopen_slot",
        json!({ "workspace_id": "w-00", "preset_id": preset_id, "plugin_id": "local.alpha" }),
    )
    .await?;
    assert_eq!(reopened["ok"], true);
    let instances = running_instances(&mut host, &host_token, 15).await?;
    let alpha = find_instance(&instances, "local.alpha")?;
    assert_eq!(alpha["mode"], "dock");
    assert_eq!(alpha["preset_id"], preset_id.as_str());
    let tabs = workspace_tabs(&mut host, &host_token, 16).await?;
    assert!(!has_plugin_tab(&tabs, "local.alpha")?);

    // 原地重启保留预设归属与形态，启动代次继续递增。
    let launch_before_restart = alpha["launch_id"].as_u64().context("launch_id")?;
    let restarted = request(
        &mut host,
        17,
        &host_token,
        "plugin.restart",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha" }),
    )
    .await?;
    assert_eq!(restarted["ok"], true);
    let instances = running_instances(&mut host, &host_token, 18).await?;
    let alpha = find_instance(&instances, "local.alpha")?;
    assert_eq!(alpha["preset_id"], preset_id.as_str());
    assert_eq!(alpha["mode"], "dock");
    assert!(alpha["launch_id"].as_u64().context("launch_id")? > launch_before_restart);
    Ok(())
}
