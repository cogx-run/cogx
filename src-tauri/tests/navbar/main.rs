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
fn find_plugin(plugins: &[Value], plugin_id: &str) -> anyhow::Result<Value> {
    plugins
        .iter()
        .find(|item| item["plugin_id"] == plugin_id)
        .cloned()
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
