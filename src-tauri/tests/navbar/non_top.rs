use super::NAV_HTML;
use super::assert_navbar_package;
use super::ready_and_collect;
use super::recv_inject_until;
use super::write_navbar_package;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::fetch_plugin_token;
use crate::common::has_log_record;
use crate::common::read_startup_logs;
use crate::common::recv_wire;
use crate::common::request;
use serde_json::json;
use std::time::Duration;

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
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.nav", "patch": { "navbar": false } }),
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
