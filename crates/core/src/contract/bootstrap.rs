use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::identifiers::PluginId;
use super::identifiers::PluginMode;
use super::identifiers::PluginName;
use super::identifiers::SourceId;
use super::identifiers::WorkspaceId;
use super::plugin::PluginMeta;

/// 插件页引导数据里的实例快照：所属工作区、插件标识与运行形态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginBootstrapInstance {
    /// 所属工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 插件标识 `<来源>.<插件名>`。
    pub plugin_id: PluginId,
    /// 插件来源标识。
    pub source: SourceId,
    /// 插件目录名。
    pub plugin_name: PluginName,
    /// 当前运行形态。
    pub mode: PluginMode,
}

/// 插件引导数据的传输方式：一般插件走共用 WS，Weblet 走 Tauri IPC。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PluginTransportKind {
    Ws,
    Ipc,
}

/// 插件页引导数据：宿主注入到插件 HTML 或 Weblet 初始化脚本，供 `window.cogx` 初始化。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginBootstrap {
    /// 固定为 `plugin`，用于区分宿主引导数据。
    #[ts(type = "\"plugin\"")]
    pub role: String,
    /// 传输方式：一般插件为 `ws`，Weblet 为 `ipc`。
    pub transport: PluginTransportKind,
    /// 本次实例的访问令牌。
    pub token: String,
    /// 本地 WS 服务地址；Weblet 走 IPC 时为空。
    pub ws_url: Option<String>,
    /// 实例快照。
    pub instance: PluginBootstrapInstance,
    /// 扫描合并后的插件元数据。
    pub meta: PluginMeta,
    /// Weblet 注入到远程页面的 `index.html` body 片段；一般插件为空。
    pub weblet_body: Option<String>,
}

/// 宿主页引导数据：宿主注入到宿主 HTML，供 `@src/api` 初始化。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HostBootstrap {
    /// 固定为 `host`，用于区分插件引导数据。
    #[ts(type = "\"host\"")]
    pub role: String,
    /// 当前宿主窗口令牌。
    pub token: String,
    /// 本地 WS 服务地址。
    pub ws_url: String,
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::HostBootstrap;
    use super::PluginBootstrap;
    use super::PluginBootstrapInstance;
    use super::PluginTransportKind;
    use crate::contract::identifiers::PluginId;
    use crate::contract::identifiers::PluginMode;
    use crate::contract::identifiers::PluginName;
    use crate::contract::identifiers::SourceId;
    use crate::contract::identifiers::WorkspaceId;
    use crate::contract::plugin::PluginMeta;
    use crate::contract::plugin::PluginPermissions;
    use crate::contract::plugin::SoloMeta;

    // 构造默认字段的插件元数据，供引导数据往返测试使用。
    fn sample_meta() -> anyhow::Result<PluginMeta> {
        Ok(PluginMeta {
            title: "demo".to_string(),
            description: String::new(),
            version: "0.0.0".to_string(),
            keywords: Vec::new(),
            icon: None,
            default_mode: PluginMode::Dock,
            navbar: false,
            solo: SoloMeta::default(),
            weblet: None,
            permissions: PluginPermissions::default(),
            config: serde_json::json!({}),
        })
    }

    // 覆盖：插件引导数据字段全部 snake_case，序列化后往返一致。
    #[test]
    fn plugin_bootstrap_round_trips_with_snake_case_fields() -> anyhow::Result<()> {
        let bootstrap = PluginBootstrap {
            role: "plugin".to_string(),
            transport: PluginTransportKind::Ws,
            token: "0123456789abcdef0123456789abcdef".to_string(),
            ws_url: Some("ws://cogx.localhost:51234/__cogxapi/ws".to_string()),
            instance: PluginBootstrapInstance {
                workspace_id: WorkspaceId::parse("w-00")?,
                plugin_id: PluginId::parse("local.demo")?,
                source: SourceId::local(),
                plugin_name: PluginName::parse("demo")?,
                mode: PluginMode::Dock,
            },
            meta: sample_meta()?,
            weblet_body: None,
        };
        let value = serde_json::to_value(&bootstrap)?;
        assert_eq!(value["role"], "plugin");
        assert_eq!(value["transport"], "ws");
        assert_eq!(value["instance"]["workspace_id"], "w-00");
        assert_eq!(value["instance"]["mode"], "dock");
        assert_eq!(value["meta"]["solo"]["min_width"], 200);
        let reparsed: PluginBootstrap = serde_json::from_value(value)?;
        assert_eq!(reparsed, bootstrap);

        let ipc = PluginBootstrap {
            role: "plugin".to_string(),
            transport: PluginTransportKind::Ipc,
            token: "0123456789abcdef0123456789abcdef".to_string(),
            ws_url: None,
            instance: PluginBootstrapInstance {
                workspace_id: WorkspaceId::parse("w-00")?,
                plugin_id: PluginId::parse("local.demo")?,
                source: SourceId::local(),
                plugin_name: PluginName::parse("demo")?,
                mode: PluginMode::Dock,
            },
            meta: sample_meta()?,
            weblet_body: Some("<p>hi</p>".to_string()),
        };
        let ipc_value = serde_json::to_value(&ipc)?;
        assert_eq!(ipc_value["transport"], "ipc");
        assert!(ipc_value["ws_url"].is_null());
        assert_eq!(ipc_value["weblet_body"], "<p>hi</p>");
        Ok(())
    }

    // 覆盖：宿主引导数据字段完整且角色固定为 host。
    #[test]
    fn host_bootstrap_serializes_role_token_and_ws_url() -> anyhow::Result<()> {
        let bootstrap = HostBootstrap {
            role: "host".to_string(),
            token: "token".to_string(),
            ws_url: "ws://cogx.localhost:51234/__cogxapi/ws".to_string(),
        };
        let value = serde_json::to_value(&bootstrap)?;
        assert_eq!(
            value,
            serde_json::json!({
                "role": "host",
                "token": "token",
                "ws_url": "ws://cogx.localhost:51234/__cogxapi/ws"
            })
        );
        let reparsed: HostBootstrap = serde_json::from_value(value)?;
        assert_eq!(reparsed, bootstrap);
        Ok(())
    }
}
