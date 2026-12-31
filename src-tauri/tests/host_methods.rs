// 宿主事件表与分发一致性测试：事件表里的每个事件都必须被解码并进入真实处理器，不能落入未知事件分支。

mod common;
use cogx_core::contract::HOST_EVENTS;
use common::TempEnv;
use common::connect_ws;
use common::request;
use serde_json::json;

// 覆盖：方法表里的全部方法都能被分发层识别，不会返回未知方法错误。
#[tokio::test]
async fn every_host_event_is_dispatched() -> anyhow::Result<()> {
    let env = TempEnv::create("host-methods")?;
    env.disable_startup_plugins()?;
    let (server, _windows) = env.start_with_windows(5).await?;
    let port = server.port;
    let host = format!("cogx.localhost:{port}");
    let token = env.host_token(port).await?;
    let mut ws = connect_ws(port, &host).await?;
    for (index, spec) in HOST_EVENTS.iter().enumerate() {
        let event = spec.name;
        // 日志类方法给一个非法类型，让处理器在产生副作用前返回参数错误。
        let data = match event {
            "log.export" | "log.cleanup" | "log.list" => {
                json!({ "filter": { "log_type": "not-a-log-type" } })
            }
            _ => json!({}),
        };
        let response = request(&mut ws, (index + 1) as u64, &token, event, data).await?;
        if let Some(error) = response.get("error") {
            let message = error
                .get("message")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            assert!(
                !message.contains("not supported"),
                "{event} fell through to unknown-event branch: {message}"
            );
        }
    }
    Ok(())
}
