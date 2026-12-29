// 分屏预设与程序坞集成测试：覆盖预设校验、打开、批量启动、占位确认重启保留令牌、形态切换与 dock.json 持久化。

#[path = "../common/mod.rs"]
mod common;

mod dock;
mod lifecycle;
mod mode_switch;

use anyhow::Context;
use common::request;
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
