// 注入通道集成测试：覆盖导航栏默认规则、页面 ready 推送、即时开关、Weblet 内容包与事件订阅限制。

#[path = "../common/mod.rs"]
mod common;

use anyhow::Context;

use cogx_core::contract::FrameKind;
use common::TempEnv;
use common::WsStream;
use common::recv_wire;
use common::send_request;
use serde_json::Value;
use serde_json::json;

mod injections;
mod non_top;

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

// 导航栏结构由 plugin-api 固定提供，不再需要内置注入资源目录。
fn write_navbar_package(_env: &TempEnv) -> anyhow::Result<()> {
    Ok(())
}

// 等待导航栏开关推送并返回 data。
async fn recv_navbar_state(ws: &mut WsStream) -> anyhow::Result<Value> {
    loop {
        let (kind, header, _payload) = recv_wire(ws).await?;
        if (kind == FrameKind::Push || header.get("event").is_some())
            && header["event"] == "_cogx_navbar"
        {
            return Ok(header["data"].clone());
        }
    }
}

// 读取工作区 plugins.json 条目数组。
fn read_store_entries(env: &TempEnv) -> anyhow::Result<Vec<Value>> {
    let path = env.workspace.join(".cogx").join("plugins.json");
    let raw = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

// 按插件标识从列表结果取视图。
fn find_plugin(plugins: &[Value], plugin_id: &str) -> anyhow::Result<Value> {
    plugins
        .iter()
        .find(|item| item["plugin_id"] == plugin_id)
        .cloned()
        .with_context(|| format!("plugin view missing: {plugin_id}"))
}

// 发送 internal.ready 并统计响应前收到的注入推送帧数量。
async fn ready_and_collect(
    ws: &mut WsStream,
    id: u64,
    token: &str,
    top: bool,
) -> anyhow::Result<(Value, usize)> {
    send_request(
        ws,
        id,
        token,
        "internal.ready",
        json!({ "top": top, "visible": top, "focused": top, "ready_state": "complete" }),
    )
    .await?;
    let mut push_count = 0usize;
    loop {
        let (kind, header, _payload) = recv_wire(ws).await?;
        if kind == FrameKind::Push || header.get("event").is_some() {
            if header["event"] == "_cogx_inject" {
                push_count += 1;
            }
            continue;
        }
        if header.get("id").and_then(Value::as_u64) == Some(id) {
            return Ok((header, push_count));
        }
    }
}
