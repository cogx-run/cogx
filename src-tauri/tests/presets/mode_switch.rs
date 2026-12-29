use crate::ALPHA_HTML;
use crate::BETA_HTML;
use crate::common::TempEnv;
use crate::common::WsStream;
use crate::common::connect_ws;
use crate::common::fetch_plugin_token;
use crate::common::request;
use crate::common::wait_for_window_request;
use crate::favorite_and_enable;
use crate::find_instance;
use crate::running_instances;
use anyhow::Context;
use cogx_tauri::window::WindowRequest;
use serde_json::Value;
use serde_json::json;

// 查询工作区当前标签页列表。
async fn workspace_tabs(
    host: &mut WsStream,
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
