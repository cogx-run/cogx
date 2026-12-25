// 生命周期集成测试：覆盖 ready 超时与页面状态同步超时只通知、不自动关闭插件。

mod common;
use anyhow::Context;
use common::PLUGIN_INDEX;
use common::TempEnv;
use common::connect_ws;
use common::extract_bootstrap;
use common::fetch_plugin_token;
use common::has_error_log;
use common::http_request;
use common::read_startup_logs;
use common::read_system_logs;
use common::request;
use serde_json::json;
use std::time::Duration;

// 覆盖：插件 HTML 页面 404/500 以 PageLoadFailed 故障通知上报；原始读取不触发故障。
#[tokio::test]
async fn plugin_page_load_failure_reports_fault() -> anyhow::Result<()> {
    let env = TempEnv::create("page-load")?;
    env.add_plugin("broken", PLUGIN_INDEX)?;
    let mut server = env.start_with_timeout(5).await?;
    let mut faults = server.take_faults().context("fault receiver")?;
    let port = server.port;
    let plugin_host = format!("broken.local.w-00.localhost:{port}");

    let page = http_request(port, "GET", Some(&plugin_host), "/missing.html", &[]).await?;
    assert_eq!(page.status, 404);
    let fault = tokio::time::timeout(Duration::from_secs(2), faults.recv())
        .await?
        .context("page load fault notice")?;
    assert_eq!(
        fault.kind,
        cogx_core::contract::PluginFaultKind::PageLoadFailed
    );
    assert_eq!(fault.plugin_id.as_str(), "local.broken");
    assert_eq!(fault.domain, "broken.local.w-00.localhost");
    assert!(fault.message.contains("404"));

    // 原始读取路径不注入页面，缺失文件不触发加载失败故障
    let raw = http_request(
        port,
        "GET",
        Some(&plugin_host),
        "/missing.html",
        &[("X-Cogx-Raw", "1")],
    )
    .await?;
    assert_eq!(raw.status, 404);
    let unexpected = tokio::time::timeout(Duration::from_millis(300), faults.recv()).await;
    assert!(unexpected.is_err());
    Ok(())
}

// 覆盖：ready 握手超时后发出故障通知并记日志，但实例与令牌保持有效。
#[tokio::test]
async fn ready_timeout_reports_fault_and_keeps_instance() -> anyhow::Result<()> {
    let env = TempEnv::create("timeout")?;
    env.add_plugin("slow", PLUGIN_INDEX)?;
    let mut server = env.start_with_timeout(1).await?;
    let mut faults = server.take_faults().context("fault receiver")?;
    let port = server.port;
    let plugin_host = format!("slow.local.w-00.localhost:{port}");
    let page = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(page.status, 200);
    let bootstrap = extract_bootstrap(&page.body_text()?)?;
    let token = bootstrap["token"].as_str().context("token")?.to_string();

    // 等待超过 1 秒超时窗口，只收到故障通知，不自动结束实例
    let fault = tokio::time::timeout(Duration::from_secs(2), faults.recv())
        .await?
        .context("fault notice")?;
    assert_eq!(
        fault.kind,
        cogx_core::contract::PluginFaultKind::ReadyTimeout
    );
    assert_eq!(fault.plugin_id.as_str(), "local.slow");
    assert_eq!(fault.domain, "slow.local.w-00.localhost");

    let page = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(page.status, 200);
    let inject = http_request(
        port,
        "GET",
        Some(&plugin_host),
        "/__plugin_api/inject.js",
        &[],
    )
    .await?;
    assert_eq!(inject.status, 200);

    // 令牌仍然有效，用户未选择关闭前实例不结束
    let host_host = format!("cogx.localhost:{port}");
    let mut ws = connect_ws(port, &host_host).await?;
    let response = request(&mut ws, 1, &token, "internal.ready", json!({})).await?;
    assert_eq!(response["ok"], true);

    let records = read_startup_logs(&env.logs)?;
    assert!(has_error_log(
        &records,
        "local.slow",
        "plugin_api_ready",
        "timed out"
    ));
    let system_records = read_system_logs(&env.logs)?;
    let mut has_fault_log = false;
    for record in &system_records {
        if record["event"] == "plugin.fault" && record["result"] == "READY_TIMEOUT" {
            has_fault_log = true;
        }
    }
    assert!(has_fault_log);
    Ok(())
}

// 覆盖：顶层可见页面未同步状态时上报状态同步超时故障，但不主动关闭插件。
#[tokio::test]
async fn page_state_timeout_reports_fault_without_closing_plugin() -> anyhow::Result<()> {
    let env = TempEnv::create("state-sync")?.with_state_sync(20, 60);
    env.add_plugin("alpha", PLUGIN_INDEX)?;
    let mut server = env.start_with_timeout(5).await?;
    let mut faults = server.take_faults().context("fault receiver")?;
    let port = server.port;
    let plugin_host = format!("alpha.local.w-00.localhost:{port}");
    let page = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(page.status, 200);
    let bootstrap = extract_bootstrap(&page.body_text()?)?;
    let token = bootstrap["token"].as_str().context("token")?.to_string();

    let host_host = format!("cogx.localhost:{port}");
    let mut ws = connect_ws(port, &host_host).await?;
    let ready = request(
        &mut ws,
        1,
        &token,
        "internal.ready",
        json!({ "top": true, "visible": true }),
    )
    .await?;
    assert_eq!(ready["ok"], true);
    assert_eq!(ready["result"]["state_sync_interval_ms"], 20);

    // 不再发送页面状态：超时后收到故障通知，但实例与页面都不关闭
    let fault = tokio::time::timeout(Duration::from_secs(2), faults.recv())
        .await?
        .context("fault notice")?;
    assert_eq!(
        fault.kind,
        cogx_core::contract::PluginFaultKind::PageStateTimeout
    );
    assert_eq!(fault.plugin_id.as_str(), "local.alpha");
    let page = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(page.status, 200);

    let system_records = read_system_logs(&env.logs)?;
    let mut has_fault_log = false;
    for record in &system_records {
        if record["event"] == "plugin.fault" && record["result"] == "PAGE_STATE_TIMEOUT" {
            has_fault_log = true;
        }
    }
    assert!(has_fault_log);
    Ok(())
}

// 覆盖：持续同步页面状态不会超时；页面隐藏期间暂停计时不报故障，恢复可见后重新计时并上报。
#[tokio::test]
async fn state_sync_keeps_alive_and_hidden_page_pauses_timeout() -> anyhow::Result<()> {
    let env = TempEnv::create("state-sync-hidden")?.with_state_sync(30, 120);
    env.add_plugin("alpha", PLUGIN_INDEX)?;
    let mut server = env.start_with_timeout(5).await?;
    let mut faults = server.take_faults().context("fault receiver")?;
    let port = server.port;
    let token = fetch_plugin_token(port, "alpha").await?;
    let host_host = format!("cogx.localhost:{port}");
    let mut ws = connect_ws(port, &host_host).await?;
    let ready = request(
        &mut ws,
        1,
        &token,
        "internal.ready",
        json!({ "top": true, "visible": true }),
    )
    .await?;
    assert_eq!(ready["ok"], true);

    // 持续同步状态：超过超时窗口也不会报故障
    for id in 2..7 {
        let synced = request(
            &mut ws,
            id,
            &token,
            "internal.page_state",
            json!({ "visible": true }),
        )
        .await?;
        assert_eq!(synced["ok"], true);
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    let silent = tokio::time::timeout(Duration::from_millis(20), faults.recv()).await;
    assert!(silent.is_err());

    // 页面隐藏：超时计时暂停，超过超时窗口也不报故障
    let hidden = request(
        &mut ws,
        10,
        &token,
        "internal.page_state",
        json!({ "visible": false }),
    )
    .await?;
    assert_eq!(hidden["ok"], true);
    let silent = tokio::time::timeout(Duration::from_millis(300), faults.recv()).await;
    assert!(silent.is_err());

    // 恢复可见后不再同步状态：重新开始计时并最终报故障
    let visible = request(
        &mut ws,
        11,
        &token,
        "internal.page_state",
        json!({ "visible": true }),
    )
    .await?;
    assert_eq!(visible["ok"], true);
    let fault = tokio::time::timeout(Duration::from_secs(2), faults.recv())
        .await?
        .context("fault notice")?;
    assert_eq!(
        fault.kind,
        cogx_core::contract::PluginFaultKind::PageStateTimeout
    );
    assert_eq!(fault.plugin_id.as_str(), "local.alpha");
    Ok(())
}
