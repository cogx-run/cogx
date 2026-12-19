use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::identifiers::{PluginId, PluginName, SourceId, WorkspaceId};

/// 启动时如何选择要打开的窗口。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StartupMode {
    /// 默认：恢复退出前最后使用的那个工作区。
    #[default]
    RestoreLastWorkspace,
    /// 启动时只打开控制中心，不展开上次的工作区。
    OpenControlCenter,
}

/// 全局设置（`~/.cogx_global/settings.json`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct GlobalSettings {
    /// 启动模式：恢复上次工作区或直接打开控制中心。
    pub startup_mode: StartupMode,
    /// 随系统启动时按顺序批量拉起勾选了“随 CogX 启动”的工作区。
    pub batch_startup_enabled: bool,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            startup_mode: StartupMode::RestoreLastWorkspace,
            batch_startup_enabled: true,
        }
    }
}

/// 插件最近一次启动的单个阶段耗时。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StartupPhaseView {
    /// 阶段名：`cogx_api_ready` / `page_ready` 等。
    pub phase: String,
    /// 距实例登记时刻的耗时（毫秒）。
    pub elapsed_ms: u64,
    /// 该阶段记录的日志级别。
    pub level: String,
    /// 可选的阶段说明（例如超时原因）。
    pub message: Option<String>,
    /// 记录时间（ISO 字符串）。
    pub time: String,
}

/// 数据管理里单个插件的占用与指标视图。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginDataView {
    pub plugin_id: PluginId,
    pub plugin_name: PluginName,
    pub source: SourceId,
    /// 展示名称；没有源码时退化为插件名。
    pub title: String,
    /// 插件源码目录占用字节数。
    pub code_bytes: u64,
    /// 插件存储目录占用字节数。
    pub data_bytes: u64,
    /// 存储配额字节数（来自授权记录，缺省 1024 MB）。
    pub quota_bytes: u64,
    /// 存储目录最近一次写入时间（Unix 毫秒）；从未写入为空。
    pub last_write_at: Option<i64>,
    /// 按实例内存估算字节数；平台拿不到时为空。
    pub memory_bytes: Option<u64>,
    /// 最近一次启动的各阶段耗时。
    pub startup_phases: Vec<StartupPhaseView>,
}

/// 工作区数据管理汇总视图。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceDataView {
    pub workspace_id: WorkspaceId,
    /// 按占用从大到小排序的插件指标列表。
    pub plugins: Vec<PluginDataView>,
    pub total_code_bytes: u64,
    pub total_data_bytes: u64,
    /// CogX 自身进程内存占用；只在界面展示，不写入日志。
    pub cogx_memory_bytes: Option<u64>,
    /// 本次采集时间（Unix 毫秒）。
    pub collected_at: i64,
}

/// 残留数据扫描到的一条待清理插件记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResidualEntryView {
    pub plugin_id: PluginId,
    pub plugin_name: PluginName,
    pub source: SourceId,
    /// 本机是否存在可用的插件源码目录。
    pub has_code: bool,
    /// `storage/<plugin_id>/` 是否存在。
    pub has_storage: bool,
    /// `auth/<plugin_id>.json` 是否存在。
    pub has_auth: bool,
    /// `config/<plugin_id>.json` 是否存在。
    pub has_config: bool,
    /// `backups/<plugin_id>/` 是否存在。
    pub has_backups: bool,
    /// 该插件残留文件合计字节数。
    pub size_bytes: u64,
}

/// 工作区残留数据报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResidualReportView {
    pub workspace_id: WorkspaceId,
    pub entries: Vec<ResidualEntryView>,
    pub total_bytes: u64,
    pub collected_at: i64,
}

/// 导入历史里的单个插件映射（无原始名）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportHistoryPluginView {
    pub source: SourceId,
    pub plugin_name: PluginName,
}

/// 一次成功导入的历史记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportHistoryView {
    pub workspace_id: WorkspaceId,
    pub imported_at: i64,
    pub plugins: Vec<ImportHistoryPluginView>,
}

/// 缓存管理里的导入会话视图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportSessionView {
    pub staging_id: String,
    /// `zip` / `html` / `directory`；损坏会话为 `unknown`。
    pub kind: String,
    pub source_name: String,
    /// 会话状态；损坏会话为 `corrupted`。
    pub status: String,
    pub error: Option<String>,
    pub size_bytes: u64,
    pub file_count: u64,
    /// 会话目录占用字节数。
    pub dir_bytes: u64,
    pub created_at: i64,
    pub updated_at: i64,
    pub imports: Vec<ImportHistoryView>,
}

/// 全局缓存管理报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CacheReportView {
    pub cache_root: String,
    pub total_bytes: u64,
    pub sessions: Vec<ImportSessionView>,
}

/// 一条日志记录的统一视图。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogEntryView {
    pub time: String,
    pub level: String,
    /// `system` / `startup` / `usage`。
    pub log_type: String,
    pub workspace_id: Option<String>,
    pub plugin_id: Option<String>,
    /// 系统日志事件名或启动阶段名。
    pub event: Option<String>,
    pub result: Option<String>,
    pub message: Option<String>,
    pub elapsed_ms: Option<u64>,
    /// 原始 JSON 记录，供展开查看全部字段。
    #[ts(type = "Record<string, unknown>")]
    pub raw: Value,
}

/// 日志查询结果（按时间倒序）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogQueryResult {
    pub entries: Vec<LogEntryView>,
    pub has_more: bool,
}

/// 日志导出结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogExportResult {
    pub path: String,
    pub count: u64,
    pub bytes: u64,
}

/// 日志清理结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogCleanupResult {
    pub deleted_files: u64,
    pub freed_bytes: u64,
}

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::GlobalSettings;
    use super::StartupMode;

    // 覆盖：默认设置恢复上次工作区并开启批量拉起，JSON 往返一致。
    #[test]
    fn global_settings_defaults_and_round_trips() -> anyhow::Result<()> {
        let settings = GlobalSettings::default();
        assert_eq!(settings.startup_mode, StartupMode::RestoreLastWorkspace);
        assert!(settings.batch_startup_enabled);

        let value = serde_json::to_value(&settings)?;
        assert_eq!(
            value,
            serde_json::json!({
                "startup_mode": "restore_last_workspace",
                "batch_startup_enabled": true
            })
        );
        let parsed: GlobalSettings = serde_json::from_value(value)?;
        assert_eq!(parsed, settings);
        Ok(())
    }

    // 覆盖：空对象落默认值，启动模式使用 snake_case 文本。
    #[test]
    fn global_settings_parse_defaults_and_mode_names() -> anyhow::Result<()> {
        let parsed: GlobalSettings = serde_json::from_str("{}")?;
        assert_eq!(parsed, GlobalSettings::default());
        let mode = serde_json::to_string(&StartupMode::OpenControlCenter)?;
        assert_eq!(mode, "\"open_control_center\"");
        Ok(())
    }
}
