// 插件 openUrl 集成测试：覆盖外部地址窗口请求、settings/open 定位、非法地址与限流。

mod common;

use std::time::Duration;

use anyhow::Context;
use cogx_tauri::window::WindowRequest;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::recv_json;
use common::request;
use serde_json::json;

// 覆盖：合法外链走窗口层、限流生效、settings/open 定位控制中心、非法地址被拒绝。
#[tokio::test]
async fn plugin_open_url_dispatches_limits_and_rejects() -> anyhow::Result<()> {
    let env = TempEnv::create("open-url")?;
    env.add_plugin("demo", common::PLUGIN_INDEX)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let control_token = env.host_token(port).await?;
    let demo_token = fetch_plugin_token(port, "demo").await?;
    let mut control = connect_ws(port, &host_host).await?;
    let mut plugin = connect_ws(port, &host_host).await?;

    // 登记控制中心宿主连接并清空启动阶段已经排队的窗口请求。
    let listed = request(&mut control, 1, &control_token, "workspace.list", json!({})).await?;
    assert_eq!(listed["ok"], true);
    while windows.try_recv().is_ok() {}

    // 合法外链：发窗口请求并返回 ok
    let opened = request(
        &mut plugin,
        1,
        &demo_token,
        "openUrl",
        json!({ "url": "https://example.com/docs?q=1" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    let first_request = windows.recv().await.context("external url request")?;
    match first_request {
        WindowRequest::OpenExternalUrl { url } => {
            assert_eq!(url, "https://example.com/docs?q=1");
        }
        other => anyhow::bail!("unexpected window request: {other:?}"),
    }

    // 1 秒内第二次调用被限流
    let limited = request(
        &mut plugin,
        2,
        &demo_token,
        "openUrl",
        json!({ "url": "https://example.com/second" }),
    )
    .await?;
    assert_eq!(limited["ok"], false);
    assert_eq!(limited["error"]["code"], "RATE_LIMITED");

    // 非法协议与参数在限流判断之前就拒绝
    let denied_file = request(
        &mut plugin,
        3,
        &demo_token,
        "openUrl",
        json!({ "url": "file:///etc/passwd" }),
    )
    .await?;
    assert_eq!(denied_file["error"]["code"], "INVALID_ARGUMENT");
    let denied_cogx = request(
        &mut plugin,
        4,
        &demo_token,
        "openUrl",
        json!({ "url": "cogx://workspace/open?workspace=w-00" }),
    )
    .await?;
    assert_eq!(denied_cogx["error"]["code"], "INVALID_ARGUMENT");
    let denied_missing = request(&mut plugin, 5, &demo_token, "openUrl", json!({})).await?;
    assert_eq!(denied_missing["error"]["code"], "INVALID_ARGUMENT");

    // 等限流间隔后打开控制中心插件面板，观察者收到 settings-open 推送
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let settings = request(
        &mut plugin,
        6,
        &demo_token,
        "openUrl",
        json!({
            "url": "cogx://settings/open?workspace=w-00&plugin=local.demo&panel=permissions"
        }),
    )
    .await?;
    assert_eq!(settings["ok"], true);
    let settings_request = windows.recv().await.context("settings request")?;
    match settings_request {
        WindowRequest::OpenControlSettings {
            workspace_id,
            plugin_id,
            panel,
        } => {
            assert_eq!(workspace_id.as_str(), "w-00");
            assert_eq!(plugin_id.as_str(), "local.demo");
            assert_eq!(panel, "permissions");
        }
        other => anyhow::bail!("unexpected window request: {other:?}"),
    }
    let mut found_push = false;
    for _ in 0..6 {
        let message = recv_json(&mut control).await?;
        if message["event"] == "settings-open" {
            assert_eq!(message["data"]["workspace_id"], "w-00");
            assert_eq!(message["data"]["plugin_id"], "local.demo");
            assert_eq!(message["data"]["panel"], "permissions");
            found_push = true;
            break;
        }
    }
    assert!(
        found_push,
        "settings-open push not delivered to control center"
    );
    Ok(())
}
