use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::identifiers::{PluginId, PluginMode, PluginName, SourceId, WorkspaceId};
use super::instance::InstanceState;
use super::preset::PresetId;
use super::workspace::WorkspaceRecord;

/// 宿主前端看到的工作区条目：登记信息加当前是否已打开。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceView {
    /// 工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 用户可见名称。
    pub name: String,
    /// 规范化后的绝对路径。
    pub path: String,
    /// 最近一次打开时间（Unix 毫秒）。
    pub last_opened_at: Option<i64>,
    /// 是否随 CogX 启动自动打开。
    pub open_on_startup: bool,
    /// 当前是否已在内存中打开。
    pub open: bool,
}

impl WorkspaceView {
    /// 由登记记录与运行时打开状态拼出视图。
    pub fn from_record(record: &WorkspaceRecord, open: bool) -> Self {
        Self {
            workspace_id: record.workspace_id.clone(),
            name: record.name.clone(),
            path: record.path.clone(),
            last_opened_at: record.last_opened_at,
            open_on_startup: record.open_on_startup,
            open,
        }
    }
}

/// 宿主前端看到的插件条目：扫描结果、收藏与运行状态合并后的快照。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginView {
    /// 插件标识 `<source>.<plugin-name>`。
    pub plugin_id: PluginId,
    pub source: SourceId,
    pub plugin_name: PluginName,
    /// 展示名称。
    pub title: String,
    pub description: String,
    pub version: String,
    /// 插件目录内的相对图标路径。
    pub icon: Option<String>,
    /// 插件元数据声明的默认形态。
    pub default_mode: PluginMode,
    /// 是否为 Weblet（网页小窗）；Weblet 只能放进分屏预设的 Solo 槽。
    pub is_weblet: bool,
    /// 导航栏有效开关：用户覆盖 > Weblet 默认开启 > 一般插件 meta.navbar。
    pub navbar: bool,
    /// 本机是否存在可用的插件源码目录。
    pub installed: bool,
    /// 是否已收藏（存在于 plugins.json）。
    pub favorited: bool,
    /// 是否已启用；只有收藏且启用的插件才会出现在 Dock 栏。
    pub enabled: bool,
    /// 源码变化时是否自动重载页面（按插件单独开启）。
    pub auto_reload: bool,
    /// 当前是否有运行实例。
    pub running: bool,
    /// 运行实例实际形态；未运行时为空。
    pub running_mode: Option<PluginMode>,
    /// 运行实例由哪个分屏预设启动；不是预设启动为空。
    pub running_preset_id: Option<PresetId>,
    /// 运行实例的状态；未运行时为空。
    pub state: Option<InstanceState>,
    /// 插件域（不含端口），用于拼插件页面地址。
    pub domain: String,
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::PluginView;
    use super::WorkspaceView;
    use crate::contract::identifiers::PluginId;
    use crate::contract::identifiers::PluginMode;
    use crate::contract::identifiers::PluginName;
    use crate::contract::identifiers::SourceId;
    use crate::contract::identifiers::WorkspaceId;
    use crate::contract::instance::InstanceState;
    use crate::contract::workspace::WorkspaceRecord;

    // 覆盖：工作区记录转视图时保留字段，并按传入状态标记 open。
    #[test]
    fn workspace_view_maps_record_fields() -> anyhow::Result<()> {
        let record = WorkspaceRecord {
            workspace_id: WorkspaceId::parse("w-00")?,
            name: "demo".to_string(),
            path: "/tmp/demo".to_string(),
            last_opened_at: Some(123),
            open_on_startup: true,
        };
        let view = WorkspaceView::from_record(&record, true);
        assert_eq!(view.workspace_id.as_str(), "w-00");
        assert_eq!(view.name, "demo");
        assert_eq!(view.path, "/tmp/demo");
        assert_eq!(view.last_opened_at, Some(123));
        assert!(view.open_on_startup);
        assert!(view.open);
        Ok(())
    }

    // 覆盖：插件视图 JSON 字段与契约一致，状态缺省为 null。
    #[test]
    fn plugin_view_serializes_expected_fields() -> anyhow::Result<()> {
        let view = PluginView {
            plugin_id: PluginId::parse("local.demo")?,
            source: SourceId::local(),
            plugin_name: PluginName::parse("demo")?,
            title: "Demo".to_string(),
            description: "desc".to_string(),
            version: "1.0.0".to_string(),
            icon: Some("./icon.png".to_string()),
            default_mode: PluginMode::Dock,
            is_weblet: false,
            navbar: true,
            installed: true,
            favorited: true,
            enabled: true,
            auto_reload: false,
            running: true,
            running_mode: Some(PluginMode::Dock),
            running_preset_id: None,
            state: Some(InstanceState::Ready),
            domain: "demo.local.w-00.localhost".to_string(),
        };
        let value = serde_json::to_value(&view)?;
        assert_eq!(value["plugin_id"], "local.demo");
        assert_eq!(value["default_mode"], "dock");
        assert_eq!(value["is_weblet"], false);
        assert_eq!(value["navbar"], true);
        assert_eq!(value["running_mode"], "dock");
        assert_eq!(value["state"], "ready");
        assert_eq!(value["domain"], "demo.local.w-00.localhost");
        let parsed: PluginView = serde_json::from_value(value)?;
        assert_eq!(parsed, view);
        Ok(())
    }
}
