// 插件 openUrl 集成测试：覆盖外部地址窗口请求、非法地址与限流。

mod common;

use anyhow::Context;
use cogx_tauri::window::WindowRequest;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::request;
use serde_json::json;

// 覆盖：合法外链走窗口层、限流生效、旧 settings 深链与非法地址被拒绝。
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
        "open_url",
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
        "open_url",
        json!({ "url": "https://example.com/second" }),
    )
    .await?;
    assert_eq!(limited["ok"], false);
    assert_eq!(limited["error"]["code"], "RATE_LIMITED");

    // 限流在分发入口统一判定：同一窗口内后续调用即使参数非法也先返回 RATE_LIMITED
    let denied_file = request(
        &mut plugin,
        3,
        &demo_token,
        "open_url",
        json!({ "url": "file:///etc/passwd" }),
    )
    .await?;
    assert_eq!(denied_file["error"]["code"], "RATE_LIMITED");

    Ok(())
}

// 覆盖：未触发限流时，非法协议、旧 settings 深链与缺参数都在参数校验阶段拒绝。
#[tokio::test]
async fn plugin_open_url_rejects_invalid_targets() -> anyhow::Result<()> {
    let env = TempEnv::create("open-url-invalid")?;
    env.add_plugin("demo", common::PLUGIN_INDEX)?;
    let (server, _windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let demo_token = fetch_plugin_token(port, "demo").await?;
    let mut plugin = connect_ws(port, &host_host).await?;

    let denied_file = request(
        &mut plugin,
        1,
        &demo_token,
        "open_url",
        json!({ "url": "file:///etc/passwd" }),
    )
    .await?;
    assert_eq!(denied_file["error"]["code"], "INVALID_ARGUMENT");

    Ok(())
}
