use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::auth::AuthRecord;
use super::config::PluginConfig;
use super::control::UiLanguage;
use super::identifiers::PluginId;
use super::identifiers::PluginMode;
use super::identifiers::PluginName;
use super::identifiers::SourceId;
use super::identifiers::WorkspaceId;
use super::plugin::PluginMeta;
use crate::identity::HOST_DOMAIN;
use crate::identity::Token;
use crate::identity::TokenIdentity;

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
    /// 本次实例的访问令牌；Weblet 走 IPC 时为空字符串，身份由 WebView 标签绑定。
    pub token: String,
    /// 本地 WS 服务地址；Weblet 走 IPC 时为空。
    pub ws_url: Option<String>,
    /// 实例快照。
    pub instance: PluginBootstrapInstance,
    /// 扫描合并后的插件元数据。
    pub meta: PluginMeta,
    /// 当前界面语言；宿主启动时已初始化，始终为具体语言代码。
    pub language: UiLanguage,
    /// 当前插件的授权快照，来自运行期令牌项（源文件 `auth/<插件标识>.json`）。
    pub auth: AuthRecord,
    /// 当前生效的用户配置值（已按 `meta.config` 校验与默认值降级）。
    pub config: PluginConfig,
    /// 导航栏有效开关：用户覆盖 > Weblet 默认开启 > 一般插件 `meta.navbar`。
    pub navbar_enabled: bool,
    /// 开发者模式开关：为 true 时一般插件 Solo 页面挂载开发者工具栏。
    pub developer_mode: bool,
}

/// 宿主页引导数据：宿主注入到宿主 HTML，供 `@cogx/ui-api` 初始化令牌与连接地址。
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

/// 由令牌身份与插件元数据组装插件页引导数据；供一般插件与 Weblet 页面下载共用。
#[allow(clippy::too_many_arguments)]
pub fn build_plugin_bootstrap(
    port: u16,
    token: &Token,
    instance: &TokenIdentity,
    meta: &PluginMeta,
    transport: PluginTransportKind,
    language: Option<UiLanguage>,
    config: PluginConfig,
    navbar_enabled: bool,
    developer_mode: bool,
) -> anyhow::Result<PluginBootstrap> {
    let ws_url = match transport {
        PluginTransportKind::Ws => Some(format!("ws://{HOST_DOMAIN}:{port}/__plugin_api/ws")),
        PluginTransportKind::Ipc => None,
    };
    let Some(workspace_id) = instance.workspace_id().cloned() else {
        return Err(anyhow::anyhow!("plugin bootstrap missing workspace id"));
    };
    let Some(plugin_id) = instance.plugin_id() else {
        return Err(anyhow::anyhow!("plugin bootstrap missing plugin id"));
    };
    let source = plugin_id.source()?;
    let plugin_name = plugin_id.plugin_name()?;
    let mode = instance.plugin_mode().unwrap_or_default();
    // Weblet 走 IPC 时身份由 WebView 标签绑定，引导数据不下发令牌。
    let token_text = match transport {
        PluginTransportKind::Ws => token.as_str().to_string(),
        PluginTransportKind::Ipc => String::new(),
    };
    Ok(PluginBootstrap {
        role: "plugin".to_string(),
        transport,
        token: token_text,
        ws_url,
        instance: PluginBootstrapInstance {
            workspace_id,
            plugin_id,
            source,
            plugin_name,
            mode,
        },
        meta: meta.clone(),
        language: language.unwrap_or_default(),
        auth: instance.auth().cloned().unwrap_or_default(),
        config,
        navbar_enabled,
        developer_mode,
    })
}

/// 组装宿主页引导数据：当前窗口令牌与本地 WS 地址；界面语言由宿主窗口通过 ui-api 读取。
pub fn build_host_bootstrap(port: u16, token: &str) -> HostBootstrap {
    HostBootstrap {
        role: "host".to_string(),
        token: token.to_string(),
        ws_url: format!("ws://{HOST_DOMAIN}:{port}/__plugin_api/ws"),
    }
}

/// 组装并序列化插件页引导 JSON，供宿主 HTTP 响应与 Weblet 初始化脚本共用。
#[allow(clippy::too_many_arguments)]
pub fn plugin_bootstrap_json(
    port: u16,
    token: &Token,
    instance: &TokenIdentity,
    meta: &PluginMeta,
    transport: PluginTransportKind,
    language: Option<UiLanguage>,
    config: PluginConfig,
    navbar_enabled: bool,
    developer_mode: bool,
) -> anyhow::Result<String> {
    let bootstrap = build_plugin_bootstrap(
        port,
        token,
        instance,
        meta,
        transport,
        language,
        config,
        navbar_enabled,
        developer_mode,
    )?;
    Ok(serde_json::to_string(&bootstrap)?)
}

/// 组装并序列化宿主页引导 JSON。
pub fn host_bootstrap_json(port: u16, token: &str) -> anyhow::Result<String> {
    let bootstrap = build_host_bootstrap(port, token);
    Ok(serde_json::to_string(&bootstrap)?)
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
    use super::build_plugin_bootstrap;
    use super::plugin_bootstrap_json;
    use crate::contract::AuthRecord;
    use crate::contract::PluginConfig;
    use crate::contract::control::UiLanguage;
    use crate::contract::identifiers::PluginId;
    use crate::contract::identifiers::PluginMode;
    use crate::contract::identifiers::PluginName;
    use crate::contract::identifiers::SourceId;
    use crate::contract::identifiers::WorkspaceId;
    use crate::contract::plugin::PluginMeta;
    use crate::contract::plugin::PluginPermissions;
    use crate::contract::plugin::SoloMeta;
    use crate::identity::Token;
    use crate::identity::TokenIdentity;

    // 构造默认字段的插件元数据，供引导数据往返测试使用。
    fn sample_meta() -> anyhow::Result<PluginMeta> {
        Ok(PluginMeta {
            title: "demo".to_string(),
            description: String::new(),
            version: "0.0.0".to_string(),
            keywords: Vec::new(),
            author: String::new(),
            icon: None,
            default_mode: PluginMode::Dock,
            navbar: false,
            solo: SoloMeta::default(),
            weblet: None,
            permissions: PluginPermissions::default(),
            config: serde_json::json!({}),
            shortcuts: Vec::new(),
        })
    }

    // 覆盖：插件引导数据字段全部 snake_case，序列化后往返一致。
    #[test]
    fn plugin_bootstrap_round_trips_with_snake_case_fields() -> anyhow::Result<()> {
        let mut config = crate::contract::PluginConfig::default();
        config
            .0
            .insert("workMinutes".to_string(), serde_json::json!(25));
        let bootstrap = PluginBootstrap {
            role: "plugin".to_string(),
            transport: PluginTransportKind::Ws,
            token: "0123456789abcdef0123456789abcdef".to_string(),
            ws_url: Some("ws://cogx.localhost:51234/__plugin_api/ws".to_string()),
            instance: PluginBootstrapInstance {
                workspace_id: WorkspaceId::parse("w-00")?,
                plugin_id: PluginId::parse("local.demo")?,
                source: SourceId::local(),
                plugin_name: PluginName::parse("demo")?,
                mode: PluginMode::Dock,
            },
            meta: sample_meta()?,
            language: UiLanguage::ZhCn,
            auth: crate::contract::AuthRecord::default(),
            config: config.clone(),
            navbar_enabled: false,
            developer_mode: true,
        };
        let value = serde_json::to_value(&bootstrap)?;
        assert_eq!(value["role"], "plugin");
        assert_eq!(value["language"], "zh-cn");
        assert_eq!(value["transport"], "ws");
        assert_eq!(value["config"]["workMinutes"], 25);
        assert_eq!(value["instance"]["workspace_id"], "w-00");
        assert_eq!(value["instance"]["mode"], "dock");
        assert_eq!(value["meta"]["solo"]["min_width"], 200);
        assert!(value.get("weblet_body").is_none());
        assert_eq!(value["navbar_enabled"], false);
        assert_eq!(value["developer_mode"], true);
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
            language: UiLanguage::En,
            auth: crate::contract::AuthRecord::default(),
            config,
            navbar_enabled: true,
            developer_mode: false,
        };
        let ipc_value = serde_json::to_value(&ipc)?;
        assert_eq!(ipc_value["language"], "en");
        assert_eq!(ipc_value["transport"], "ipc");
        assert!(ipc_value["ws_url"].is_null());
        assert!(ipc_value.get("weblet_body").is_none());
        assert_eq!(ipc_value["navbar_enabled"], true);
        assert_eq!(ipc_value["developer_mode"], false);
        Ok(())
    }

    // 覆盖：宿主引导数据字段完整且角色固定为 host，不再携带语言（由 ui-api 读取）。
    #[test]
    fn host_bootstrap_serializes_role_token_and_ws_url() -> anyhow::Result<()> {
        let bootstrap = HostBootstrap {
            role: "host".to_string(),
            token: "token".to_string(),
            ws_url: "ws://cogx.localhost:51234/__plugin_api/ws".to_string(),
        };
        let value = serde_json::to_value(&bootstrap)?;
        assert_eq!(
            value,
            serde_json::json!({
                "role": "host",
                "token": "token",
                "ws_url": "ws://cogx.localhost:51234/__plugin_api/ws"
            })
        );
        assert!(value.get("language").is_none());
        let reparsed: HostBootstrap = serde_json::from_value(value)?;
        assert_eq!(reparsed, bootstrap);
        Ok(())
    }

    // 覆盖：IPC 引导数据不下发令牌，WS 引导数据保留令牌与 WS 地址。
    #[test]
    fn build_plugin_bootstrap_hides_token_for_ipc() -> anyhow::Result<()> {
        let instance = TokenIdentity::plugin(
            WorkspaceId::parse("w-00")?,
            SourceId::local(),
            PluginName::parse("site")?,
            PluginMode::Solo,
            "weblet-w-00-local-site".to_string(),
            1765584000123,
            AuthRecord::default(),
        );
        let token = Token::parse("0123456789abcdef0123456789abcdef")?;
        let meta = sample_meta()?;

        let ipc = build_plugin_bootstrap(
            51234,
            &token,
            &instance,
            &meta,
            PluginTransportKind::Ipc,
            None,
            PluginConfig::default(),
            true,
            false,
        )?;
        assert_eq!(ipc.transport, PluginTransportKind::Ipc);
        assert_eq!(ipc.token, "");
        assert_eq!(ipc.ws_url, None);
        let ipc_json = plugin_bootstrap_json(
            51234,
            &token,
            &instance,
            &meta,
            PluginTransportKind::Ipc,
            None,
            PluginConfig::default(),
            true,
            false,
        )?;
        assert!(!ipc_json.contains(token.as_str()));

        let ws = build_plugin_bootstrap(
            51234,
            &token,
            &instance,
            &meta,
            PluginTransportKind::Ws,
            None,
            PluginConfig::default(),
            false,
            true,
        )?;
        assert_eq!(ws.transport, PluginTransportKind::Ws);
        assert_eq!(ws.token, token.as_str());
        assert!(ws.developer_mode);
        assert_eq!(
            ws.ws_url.as_deref(),
            Some("ws://cogx.localhost:51234/__plugin_api/ws")
        );
        Ok(())
    }
}
