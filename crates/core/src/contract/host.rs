use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::auth::AuthRecord;
use super::identifiers::{PluginId, PluginName, SourceId, WorkspaceId};
use super::plugin::{PluginEntry, PluginMeta, PluginReadme};
use super::workspace::WorkspacePreferences;
use super::workspace::WorkspaceRecord;

/// 宿主前端看到的工作区资源：登记信息、运行时状态与工作区偏好。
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
    /// 磁盘路径当前是否不可用（失效提醒）。
    pub missing: bool,
    /// 工作区级偏好：主题、主题时间表、打开方式与保留标签等。
    pub preferences: WorkspacePreferences,
    /// `.cogx/plugins` 是否非空（至少有一个插件目录），用于插件工坊显示私有源。
    pub has_private_plugins: bool,
}

impl WorkspaceView {
    /// 由登记记录与运行时打开状态拼出视图（偏好按默认值）。
    pub fn from_record(record: &WorkspaceRecord, open: bool) -> Self {
        Self::from_record_details(record, open, false, &WorkspacePreferences::default())
    }

    /// 由登记记录、打开状态、失效状态与工作区偏好拼出视图。
    pub fn from_record_details(
        record: &WorkspaceRecord,
        open: bool,
        missing: bool,
        preferences: &WorkspacePreferences,
    ) -> Self {
        Self {
            workspace_id: record.workspace_id.clone(),
            name: record.name.clone(),
            path: record.path.clone(),
            last_opened_at: record.last_opened_at,
            open_on_startup: record.open_on_startup,
            open,
            missing,
            preferences: preferences.clone(),
            has_private_plugins: workspace_has_private_plugins(&record.path),
        }
    }
}

// 检查工作区 `.cogx/plugins` 是否存在非空插件目录。
fn workspace_has_private_plugins(root: &str) -> bool {
    let plugins_root = std::path::Path::new(root).join(".cogx").join("plugins");
    let Ok(entries) = cogx_fs::read_dir(&plugins_root) else {
        return false;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            return true;
        }
    }
    false
}

/// 宿主前端看到的插件资源：原始扫描元数据与登记记录，不做有效状态与占用计算。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginView {
    /// 插件标识 `<source>.<plugin-name>`。
    pub plugin_id: PluginId,
    /// 插件来源标识。
    pub source: SourceId,
    /// 插件名（标识中点后的部分）。
    pub plugin_name: PluginName,
    /// 本机是否存在可用源码目录；`false` 时表示待安装插件。
    pub installed: bool,
    /// 插件域（不含端口），用于拼插件页面地址。
    pub domain: String,
    /// 图标在插件域内的相对路径；无图标或校验失败时为空。
    pub icon_path: Option<String>,
    /// 扫描得到的原始元数据；未安装为空。
    pub meta: Option<PluginMeta>,
    /// `plugins.json` 中的原始登记项；未登记为空。
    pub record: Option<PluginEntry>,
}

/// 插件详情：原始插件资源加说明书原文。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginDetailView {
    /// 插件原始资源。
    pub plugin: PluginView,
    /// 插件说明书原文；未声明或读取失败为空。
    pub readme: Option<PluginReadme>,
}

/// 插件授权记录条目：插件标识与原始授权记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PermissionRecordView {
    /// 插件标识 `<source>.<plugin-name>`。
    pub plugin_id: PluginId,
    /// 落盘的授权记录。
    pub record: AuthRecord,
}

/// 备份类别：插件源码快照或主题快照。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BackupKind {
    /// 插件源码快照。
    Plugin,
    /// 主题快照。
    Theme,
}

/// 单个备份快照视图：插件与主题通用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BackupView {
    /// 备份类别。
    pub kind: BackupKind,
    /// 所属工作区短 ID；全局主题备份为空。
    pub workspace_id: Option<WorkspaceId>,
    /// 目标标识：插件标识或主题标识。
    pub target_id: String,
    /// 备份目录名（`<时间戳>_<版本>`）。
    pub name: String,
    /// 快照时间（Unix 毫秒）。
    pub timestamp_ms: i64,
    /// 快照时的版本。
    pub version: String,
    /// 快照占用字节数。
    pub size_bytes: u64,
    /// 目标当前是否在使用中；插件运行中或主题为当前选中主题时不可回退。
    pub in_use: bool,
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
    use super::PermissionRecordView;
    use super::PluginView;
    use super::WorkspaceView;
    use crate::contract::AuthRecord;
    use crate::contract::identifiers::PluginId;
    use crate::contract::identifiers::PluginName;
    use crate::contract::identifiers::SourceId;
    use crate::contract::identifiers::WorkspaceId;
    use crate::contract::plugin::PluginEntry;
    use crate::contract::workspace::WorkspacePreferences;
    use crate::contract::workspace::WorkspaceRecord;

    // 覆盖：工作区记录转视图时保留字段，并按传入状态标记 open 与偏好。
    #[test]
    fn workspace_view_maps_record_fields() -> anyhow::Result<()> {
        let record = WorkspaceRecord {
            workspace_id: WorkspaceId::parse("w-00")?,
            name: "demo".to_string(),
            path: "/tmp/demo".to_string(),
            last_opened_at: Some(123),
            open_on_startup: true,
        };
        let preferences = WorkspacePreferences {
            clear_auth_on_update: false,
            open_with: vec!["explorer".to_string(), "cursor".to_string()],
            keep_tabs_on_close: true,
            theme: "local.dark".to_string(),
            theme_schedule: crate::contract::ThemeScheduleConfig::default(),
        };
        let view = WorkspaceView::from_record_details(&record, true, false, &preferences);
        assert_eq!(view.workspace_id.as_str(), "w-00");
        assert_eq!(view.name, "demo");
        assert_eq!(view.path, "/tmp/demo");
        assert_eq!(view.last_opened_at, Some(123));
        assert!(view.open_on_startup);
        assert!(view.open);
        assert!(!view.missing);
        assert_eq!(view.preferences, preferences);

        let default_view = WorkspaceView::from_record(&record, false);
        assert!(!default_view.open);
        assert_eq!(default_view.preferences, WorkspacePreferences::default());
        Ok(())
    }

    // 覆盖：插件资源只携带原始元数据与登记记录，不再输出派生字段。
    #[test]
    fn plugin_view_serializes_raw_resources() -> anyhow::Result<()> {
        let plugin_id = PluginId::parse("local.demo")?;
        let record = PluginEntry {
            source: SourceId::local(),
            plugin_name: PluginName::parse("demo")?,
            source_url: None,
            favorited: true,
            enabled: true,
            default_mode: None,
            open_with_workspace: false,
            navbar: None,
            auto_reload: false,
        };
        let view = PluginView {
            plugin_id: plugin_id.clone(),
            source: SourceId::local(),
            plugin_name: PluginName::parse("demo")?,
            installed: false,
            domain: "demo.local.w-00.localhost".to_string(),
            icon_path: None,
            meta: None,
            record: Some(record.clone()),
        };
        let value = serde_json::to_value(&view)?;
        assert_eq!(value["plugin_id"], "local.demo");
        assert_eq!(value["installed"], false);
        assert_eq!(value["domain"], "demo.local.w-00.localhost");
        assert!(value.get("meta").is_some());
        assert_eq!(value["record"]["favorited"], true);
        assert!(value.get("title").is_none());
        assert!(value.get("running").is_none());
        let parsed: PluginView = serde_json::from_value(value)?;
        assert_eq!(parsed, view);
        Ok(())
    }

    // 覆盖：授权记录条目按插件标识与记录序列化。
    #[test]
    fn permission_record_serializes_plugin_id_and_record() -> anyhow::Result<()> {
        let view = PermissionRecordView {
            plugin_id: PluginId::parse("local.demo")?,
            record: AuthRecord::default(),
        };
        let value = serde_json::to_value(&view)?;
        assert_eq!(value["plugin_id"], "local.demo");
        assert_eq!(value["record"]["quota_mb"], 1024);
        Ok(())
    }
}
