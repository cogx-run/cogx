use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::identifiers::PluginId;
use super::identifiers::PluginMode;
use super::identifiers::PluginName;
use super::identifiers::SourceId;
use super::identifiers::WorkspaceId;

/// Solo 窗口首次启动的默认预设；之后由用户在控制中心调整。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SoloMeta {
    pub width: u32,
    pub height: u32,
    pub min_width: u32,
    pub min_height: u32,
    pub frame: bool,
    pub transparent: bool,
}

impl Default for SoloMeta {
    fn default() -> Self {
        Self {
            width: 360,
            height: 480,
            min_width: 200,
            min_height: 200,
            frame: false,
            transparent: false,
        }
    }
}

/// Weblet 声明；存在合法 url 时进入网页小窗模式。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WebletMeta {
    pub url: String,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub stay_in_window: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NetworkPermission {
    pub host: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspacePermission {
    pub access: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginPermissions {
    #[serde(default)]
    pub network: Vec<NetworkPermission>,
    #[serde(default)]
    pub workspace: Vec<WorkspacePermission>,
}

/// `index.html` 合并降级后的只读元数据，扫描时生成并存入内存缓存。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginMeta {
    pub title: String,
    pub description: String,
    pub version: String,
    pub keywords: Vec<String>,
    pub icon: Option<String>,
    pub default_mode: PluginMode,
    pub navbar: bool,
    pub solo: SoloMeta,
    pub weblet: Option<WebletMeta>,
    pub permissions: PluginPermissions,
    #[ts(type = "Record<string, unknown>")]
    pub config: Value,
}

/// 插件故障类型，宿主据此提示用户，不自动关闭插件。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PluginFaultKind {
    ReadyTimeout,
    HeartbeatTimeout,
}

/// 发给窗口层的插件故障通知。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginFault {
    pub kind: PluginFaultKind,
    pub workspace_id: WorkspaceId,
    pub plugin_id: PluginId,
    pub domain: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginEntry {
    pub source: SourceId,
    pub plugin_name: PluginName,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub default_mode: Option<PluginMode>,
    #[serde(default)]
    pub open_with_workspace: bool,
    #[serde(default)]
    pub navbar: Option<bool>,
    #[serde(default)]
    pub auto_reload: bool,
}

impl PluginEntry {
    /// 磁盘上不重复存 plugin_id，加载时由 source 与 plugin_name 拼一次。
    pub fn plugin_id(&self) -> PluginId {
        PluginId::from_parts(&self.source, &self.plugin_name)
    }
}

#[cfg(test)]
mod tests {
    use super::PluginEntry;
    use crate::contract::identifiers::PluginId;
    use crate::contract::identifiers::PluginMode;
    use crate::contract::identifiers::PluginName;
    use crate::contract::identifiers::SourceId;

    #[test]
    fn plugin_entry_defaults_missing_optional_fields() -> anyhow::Result<()> {
        let entry: PluginEntry =
            serde_json::from_str("{\"source\":\"local\",\"plugin_name\":\"my-tool\"}")?;
        assert_eq!(entry.source, SourceId::local());
        assert_eq!(entry.plugin_name, PluginName::parse("my-tool")?);
        assert!(!entry.enabled);
        assert_eq!(entry.default_mode, None);
        assert!(!entry.open_with_workspace);
        assert_eq!(entry.navbar, None);
        assert!(!entry.auto_reload);
        assert_eq!(entry.plugin_id(), PluginId::parse("local.my-tool")?);

        let value = serde_json::to_value(&entry)?;
        assert_eq!(
            value,
            serde_json::json!({
                "source": "local",
                "plugin_name": "my-tool",
                "enabled": false,
                "default_mode": null,
                "open_with_workspace": false,
                "navbar": null,
                "auto_reload": false
            })
        );
        Ok(())
    }

    #[test]
    fn plugin_entry_round_trips() -> anyhow::Result<()> {
        let entry = PluginEntry {
            source: SourceId::local(),
            plugin_name: PluginName::parse("my-tool")?,
            enabled: true,
            default_mode: Some(PluginMode::Solo),
            open_with_workspace: true,
            navbar: Some(false),
            auto_reload: true,
        };
        let reparsed: PluginEntry = serde_json::from_str(&serde_json::to_string(&entry)?)?;
        assert_eq!(reparsed, entry);
        Ok(())
    }

    #[test]
    fn plugin_entry_rejects_invalid_identity() {
        let missing_source = serde_json::from_str::<PluginEntry>("{\"plugin_name\":\"my-tool\"}");
        assert!(missing_source.is_err());
        let bad_action = serde_json::from_str::<PluginEntry>(
            "{\"source\":\"official\",\"plugin_name\":\"my-tool\"}",
        );
        assert!(bad_action.is_err());
        let bad_name =
            serde_json::from_str::<PluginEntry>("{\"source\":\"local\",\"plugin_name\":\"Bad\"}");
        assert!(bad_name.is_err());
    }
}
