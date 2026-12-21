use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::identifiers::{PluginId, PluginMode, PluginName, SourceId, WorkspaceId};
use super::instance::InstanceState;
use super::preset::PresetId;
use super::workspace::ExternalEditor;
use super::workspace::WorkspacePreferences;
use super::workspace::WorkspaceRecord;
use crate::theme::workspace_theme_color;

/// 宿主前端看到的工作区条目：登记信息加当前是否已打开与派生展示信息。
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
    /// 主题色：按短 ID 哈希映射到固定色板，不落盘。
    pub theme_color: String,
    /// 磁盘路径当前是否不可用（失效提醒）。
    pub missing: bool,
    /// 当前工作区可识别的插件数量。
    pub plugin_count: u32,
    /// 当前工作区可识别的插件展示名称列表。
    pub plugin_titles: Vec<String>,
    /// 升级或重新导入时是否清空授权。
    pub clear_auth_on_update: bool,
    /// 打开工作区使用的外部编辑器。
    pub external_editor: ExternalEditor,
}

impl WorkspaceView {
    /// 由登记记录与运行时打开状态拼出视图（派生字段按默认值）。
    pub fn from_record(record: &WorkspaceRecord, open: bool) -> Self {
        Self::from_record_details(
            record,
            open,
            false,
            Vec::new(),
            &WorkspacePreferences::default(),
        )
    }

    /// 由登记记录、打开状态、插件名称列表与工作区偏好拼出视图。
    pub fn from_record_details(
        record: &WorkspaceRecord,
        open: bool,
        missing: bool,
        plugin_titles: Vec<String>,
        preferences: &WorkspacePreferences,
    ) -> Self {
        Self {
            workspace_id: record.workspace_id.clone(),
            name: record.name.clone(),
            path: record.path.clone(),
            last_opened_at: record.last_opened_at,
            open_on_startup: record.open_on_startup,
            open,
            theme_color: workspace_theme_color(&record.workspace_id).to_string(),
            missing,
            plugin_count: plugin_titles.len() as u32,
            plugin_titles,
            clear_auth_on_update: preferences.clear_auth_on_update,
            external_editor: preferences.external_editor,
        }
    }
}

/// 宿主前端看到的插件条目：扫描结果、收藏与运行状态合并后的快照。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginView {
    /// 插件标识 `<source>.<plugin-name>`。
    pub plugin_id: PluginId,
    /// 插件来源标识。
    pub source: SourceId,
    /// 插件名（标识中点后的部分）。
    pub plugin_name: PluginName,
    /// 展示名称。
    pub title: String,
    /// 插件描述。
    pub description: String,
    /// 插件版本号。
    pub version: String,
    /// 插件目录内的相对图标路径。
    pub icon: Option<String>,
    /// 图标文件内容生成的 data URL；无图标或读取失败时为空。
    pub icon_data_url: Option<String>,
    /// 插件元数据声明的默认形态。
    pub default_mode: PluginMode,
    /// 是否为 Weblet（网页小窗）；Weblet 只能放进分屏预设的 Solo 槽。
    pub is_weblet: bool,
    /// 导航栏有效开关：用户覆盖 > Weblet 默认开启 > 一般插件 meta.navbar。
    pub navbar: bool,
    /// 是否有可配置项（meta.config 含至少一个字段）。
    pub configurable: bool,
    /// 是否随工作区启动自动打开。
    pub open_with_workspace: bool,
    /// 是否已授权网络权限。
    pub authorized_network: bool,
    /// 是否已授权工作区权限。
    pub authorized_workspace: bool,
    /// 插件源码目录占用字节数。
    pub code_bytes: u64,
    /// 插件存储目录占用字节数。
    pub data_bytes: u64,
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

/// 单个插件源码备份快照视图：用于控制中心安全备份列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginBackupView {
    /// 所属工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 插件标识 `<来源>.<插件名>`。
    pub plugin_id: PluginId,
    /// 备份目录名（`<时间戳>_<版本>`）。
    pub name: String,
    /// 快照时间（Unix 毫秒）。
    pub timestamp_ms: i64,
    /// 快照时的插件版本。
    pub version: String,
    /// 快照占用字节数。
    pub size_bytes: u64,
    /// 该插件当前是否有运行中的实例；运行中不可回退。
    pub plugin_running: bool,
}

/// 备份清理结果：删除的快照数量与释放字节数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BackupCleanupResult {
    /// 删除的备份快照数量。
    pub deleted_backups: u64,
    /// 释放的磁盘字节数。
    pub freed_bytes: u64,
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
        assert_eq!(
            view.theme_color,
            crate::workspace_theme_color(&record.workspace_id)
        );
        assert!(!view.missing);
        assert_eq!(view.plugin_count, 0);
        assert!(view.plugin_titles.is_empty());
        assert!(view.clear_auth_on_update);
        assert_eq!(
            view.external_editor,
            crate::contract::ExternalEditor::Vscode
        );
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
            icon_data_url: None,
            default_mode: PluginMode::Dock,
            is_weblet: false,
            navbar: true,
            configurable: true,
            open_with_workspace: true,
            authorized_network: true,
            authorized_workspace: false,
            code_bytes: 128,
            data_bytes: 64,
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
        assert_eq!(value["configurable"], true);
        assert_eq!(value["open_with_workspace"], true);
        assert_eq!(value["authorized_network"], true);
        assert_eq!(value["authorized_workspace"], false);
        assert_eq!(value["code_bytes"], 128);
        assert_eq!(value["data_bytes"], 64);
        assert_eq!(value["running_mode"], "dock");
        assert_eq!(value["state"], "ready");
        assert_eq!(value["domain"], "demo.local.w-00.localhost");
        let parsed: PluginView = serde_json::from_value(value)?;
        assert_eq!(parsed, view);
        Ok(())
    }
}
