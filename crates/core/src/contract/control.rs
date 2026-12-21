use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::identifiers::{PluginId, PluginMode, PluginName, SourceId, WorkspaceId};
use super::instance::InstanceState;
use super::preset::PresetId;
use super::state::SoloWindowState;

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

/// 退出偏好：常驻系统托盘或关掉最后一个主窗后彻底退出。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExitMode {
    /// 默认：关掉所有窗口后仍在后台运行，托盘图标常驻。
    #[default]
    KeepInTray,
    /// 关掉最后一个主窗后彻底退出 CogX。
    QuitOnLastWindow,
}

/// 界面语言：只保存具体语言代码，不存在 system 选项。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UiLanguage {
    /// 简体中文。
    #[default]
    ZhCn,
    /// English。
    En,
}

impl UiLanguage {
    /// 语言代码的稳定文本，与序列化结果保持一致。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ZhCn => "zh-cn",
            Self::En => "en",
        }
    }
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
    /// 界面语言；为空表示尚未确定，由控制中心首次启动按系统语言写入。
    pub language: Option<UiLanguage>,
    /// 退出偏好：常驻托盘或关掉最后一个主窗后彻底退出。
    pub exit_mode: ExitMode,
    /// 网络代理地址（HTTP 或 SOCKS5）；为空表示直连。
    pub network_proxy: Option<String>,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            startup_mode: StartupMode::RestoreLastWorkspace,
            batch_startup_enabled: true,
            language: None,
            exit_mode: ExitMode::KeepInTray,
            network_proxy: None,
        }
    }
}

/// 前端下发的原生界面文案：托盘菜单与 Rust 创建的窗口标题。
///
/// Rust 侧不维护译文；字段统一 snake_case，空字段由调用处回退兜底文案。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct UiLabels {
    /// 控制中心窗口标题。
    pub control_window_title: String,
    /// 通知卡窗标题。
    pub notify_window_title: String,
    /// 确认浮窗标题。
    pub confirm_window_title: String,
    /// 故障弹窗标题。
    pub fault_window_title: String,
    /// 授权提示窗标题。
    pub auth_window_title: String,
    /// 独立程序坞窗口标题。
    pub dock_window_title: String,
    /// 托盘：显示控制中心。
    pub tray_show_control: String,
    /// 托盘：工作区子菜单标题。
    pub tray_workspace_menu: String,
    /// 托盘：无工作区占位。
    pub tray_workspace_empty: String,
    /// 托盘：工作区已打开后缀模板，`{name}` 替换为工作区名。
    pub tray_workspace_open: String,
    /// 托盘：挂件子菜单标题。
    pub tray_solo_menu: String,
    /// 托盘：显示全部挂件。
    pub tray_show_all: String,
    /// 托盘：隐藏全部挂件。
    pub tray_hide_all: String,
    /// 托盘：关闭全部鼠标穿透。
    pub tray_clear_click_through: String,
    /// 托盘：无运行中挂件占位。
    pub tray_solo_empty: String,
    /// 托盘：隐藏指定挂件模板，`{title}` 替换为挂件标题。
    pub tray_solo_hide: String,
    /// 托盘：显示指定挂件模板，`{title}` 替换为挂件标题。
    pub tray_solo_show: String,
    /// 托盘：置顶指定挂件模板，`{title}` 替换为挂件标题。
    pub tray_solo_top: String,
    /// 托盘：取消置顶指定挂件模板，`{title}` 替换为挂件标题。
    pub tray_solo_untop: String,
    /// 托盘：开启指定挂件穿透模板，`{title}` 替换为挂件标题。
    pub tray_solo_click_enable: String,
    /// 托盘：关闭指定挂件穿透模板，`{title}` 替换为挂件标题。
    pub tray_solo_click_disable: String,
    /// 托盘：关闭指定挂件模板，`{title}` 替换为挂件标题。
    pub tray_solo_close: String,
    /// 托盘：退出 CogX。
    pub tray_quit: String,
}

impl Default for UiLabels {
    fn default() -> Self {
        Self {
            control_window_title: "CogX".to_string(),
            notify_window_title: "CogX".to_string(),
            confirm_window_title: "CogX".to_string(),
            fault_window_title: "CogX".to_string(),
            auth_window_title: "CogX".to_string(),
            dock_window_title: "CogX".to_string(),
            tray_show_control: "Show Control Center".to_string(),
            tray_workspace_menu: "Workspaces".to_string(),
            tray_workspace_empty: "No workspaces".to_string(),
            tray_workspace_open: "{name} (open)".to_string(),
            tray_solo_menu: "Widgets".to_string(),
            tray_show_all: "Show All Widgets".to_string(),
            tray_hide_all: "Hide All Widgets".to_string(),
            tray_clear_click_through: "Disable All Click-Through".to_string(),
            tray_solo_empty: "No running widgets".to_string(),
            tray_solo_hide: "Hide: {title}".to_string(),
            tray_solo_show: "Show: {title}".to_string(),
            tray_solo_top: "Always on Top: {title}".to_string(),
            tray_solo_untop: "Cancel Always on Top: {title}".to_string(),
            tray_solo_click_enable: "Enable Click-Through: {title}".to_string(),
            tray_solo_click_disable: "Disable Click-Through: {title}".to_string(),
            tray_solo_close: "Close Widget: {title}".to_string(),
            tray_quit: "Quit CogX".to_string(),
        }
    }
}

impl UiLabels {
    /// 用给定值替换模板中的占位符（如 `{title}`、`{name}`）。
    pub fn format_template(template: &str, placeholder: &str, value: &str) -> String {
        template.replace(placeholder, value)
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
    /// 插件标识 `<source>.<plugin-name>`。
    pub plugin_id: PluginId,
    /// 插件名（标识中点后的部分）。
    pub plugin_name: PluginName,
    /// 插件来源标识。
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
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 按占用从大到小排序的插件指标列表。
    pub plugins: Vec<PluginDataView>,
    /// 全部插件源码占用合计字节数。
    pub total_code_bytes: u64,
    /// 全部插件数据占用合计字节数。
    pub total_data_bytes: u64,
    /// CogX 自身进程内存占用；只在界面展示，不写入日志。
    pub cogx_memory_bytes: Option<u64>,
    /// 本次采集时间（Unix 毫秒）。
    pub collected_at: i64,
}

/// 运行中的插件实例视图：形态、运行时长与 Solo/Weblet 窗口外观。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RunningPluginView {
    /// 插件标识 `<source>.<plugin-name>`。
    pub plugin_id: PluginId,
    /// 展示名称。
    pub title: String,
    /// 当前运行形态。
    pub mode: PluginMode,
    /// 是否为 Weblet（网页小窗）。
    pub is_weblet: bool,
    /// 实例生命周期状态。
    pub state: InstanceState,
    /// 实例启动时间（Unix 毫秒）。
    pub started_at: Option<i64>,
    /// 由哪个分屏预设启动；不是预设启动为空。
    pub preset_id: Option<PresetId>,
    /// Solo/Weblet 窗口状态；Dock 形态为空。
    pub solo_window: Option<SoloWindowState>,
    /// Solo 窗口开发者工具是否打开；Dock 形态恒为 false。
    pub devtools_open: bool,
    /// 按进程增量粗估的内存字节数；平台拿不到或尚未采样为空。
    pub memory_bytes: Option<u64>,
}

/// 残留数据扫描到的一条待清理插件记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResidualEntryView {
    /// 插件标识 `<source>.<plugin-name>`。
    pub plugin_id: PluginId,
    /// 插件名（标识中点后的部分）。
    pub plugin_name: PluginName,
    /// 插件来源标识。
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
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 扫描到的残留条目列表。
    pub entries: Vec<ResidualEntryView>,
    /// 全部残留条目合计字节数。
    pub total_bytes: u64,
    /// 本次扫描时间（Unix 毫秒）。
    pub collected_at: i64,
}

/// 导入历史里的单个插件映射（无原始名）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportHistoryPluginView {
    /// 插件来源标识。
    pub source: SourceId,
    /// 插件名（标识中点后的部分）。
    pub plugin_name: PluginName,
}

/// 一次成功导入的历史记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportHistoryView {
    /// 导入到的目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 导入完成时间（Unix 毫秒）。
    pub imported_at: i64,
    /// 本次导入生成的插件标识列表。
    pub plugins: Vec<ImportHistoryPluginView>,
}

/// 缓存管理里的导入会话视图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportSessionView {
    /// 暂存会话编号，对应 `cache/import/<staging_id>/`。
    pub staging_id: String,
    /// `zip` / `html` / `directory`；损坏会话为 `unknown`。
    pub kind: String,
    /// 上传的原始文件名或来源名。
    pub source_name: String,
    /// 会话状态；损坏会话为 `corrupted`。
    pub status: String,
    /// 会话错误信息；正常会话为空。
    pub error: Option<String>,
    /// 暂存内容字节数。
    pub size_bytes: u64,
    /// 暂存内容文件数。
    pub file_count: u64,
    /// 会话目录占用字节数。
    pub dir_bytes: u64,
    /// 会话创建时间（Unix 毫秒）。
    pub created_at: i64,
    /// 会话最近更新时间（Unix 毫秒）。
    pub updated_at: i64,
    /// 该会话已完成的导入历史。
    pub imports: Vec<ImportHistoryView>,
}

/// 全局缓存管理报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CacheReportView {
    /// 全局缓存根目录文本。
    pub cache_root: String,
    /// 全部缓存会话占用合计字节数。
    pub total_bytes: u64,
    /// 当前缓存中的导入会话列表。
    pub sessions: Vec<ImportSessionView>,
}

/// 一条日志记录的统一视图。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogEntryView {
    /// 记录时间（ISO 字符串）。
    pub time: String,
    /// 日志级别：`info` / `warn` / `error`。
    pub level: String,
    /// `system` / `startup` / `usage`。
    pub log_type: String,
    /// 关联的工作区短 ID；全局记录为空。
    pub workspace_id: Option<String>,
    /// 关联的插件标识；无插件归属为空。
    pub plugin_id: Option<String>,
    /// 系统日志事件名或启动阶段名。
    pub event: Option<String>,
    /// 执行结果或错误码。
    pub result: Option<String>,
    /// 可选的说明或错误信息（已脱敏）。
    pub message: Option<String>,
    /// 启动阶段或耗时记录（毫秒）。
    pub elapsed_ms: Option<u64>,
    /// 原始 JSON 记录，供展开查看全部字段。
    #[ts(type = "Record<string, unknown>")]
    pub raw: Value,
}

/// 日志查询结果（按时间倒序）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogQueryResult {
    /// 当前页的日志记录。
    pub entries: Vec<LogEntryView>,
    /// 是否还有更多匹配记录未返回。
    pub has_more: bool,
}

/// 日志导出结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogExportResult {
    /// 导出文件在 `<logs>/exports/` 下的路径。
    pub path: String,
    /// 导出记录条数。
    pub count: u64,
    /// 导出文件字节数。
    pub bytes: u64,
}

/// 日志清理结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogCleanupResult {
    /// 删除的日志文件数。
    pub deleted_files: u64,
    /// 释放的磁盘字节数。
    pub freed_bytes: u64,
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::GlobalSettings;
    use super::RunningPluginView;
    use super::StartupMode;
    use super::UiLabels;
    use super::UiLanguage;
    use crate::contract::identifiers::PluginId;
    use crate::contract::identifiers::PluginMode;
    use crate::contract::instance::InstanceState;
    use crate::contract::state::SoloWindowState;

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
                "batch_startup_enabled": true,
                "language": null,
                "exit_mode": "keep_in_tray",
                "network_proxy": null
            })
        );
        let parsed: GlobalSettings = serde_json::from_value(value)?;
        assert_eq!(parsed, settings);
        Ok(())
    }

    // 覆盖：退出偏好使用 snake_case 文本并支持两种取值。
    #[test]
    fn exit_mode_serializes_snake_case() -> anyhow::Result<()> {
        use super::ExitMode;
        assert_eq!(
            serde_json::to_string(&ExitMode::KeepInTray)?,
            "\"keep_in_tray\""
        );
        assert_eq!(
            serde_json::to_string(&ExitMode::QuitOnLastWindow)?,
            "\"quit_on_last_window\""
        );
        let parsed: ExitMode = serde_json::from_str("\"quit_on_last_window\"")?;
        assert_eq!(parsed, ExitMode::QuitOnLastWindow);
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

    // 覆盖：界面语言使用 kebab-case 语言代码，只接受具体语言值。
    #[test]
    fn ui_language_serializes_concrete_codes() -> anyhow::Result<()> {
        assert_eq!(serde_json::to_string(&UiLanguage::ZhCn)?, "\"zh-cn\"");
        assert_eq!(serde_json::to_string(&UiLanguage::En)?, "\"en\"");
        assert_eq!(UiLanguage::ZhCn.as_str(), "zh-cn");
        let parsed: UiLanguage = serde_json::from_str("\"en\"")?;
        assert_eq!(parsed, UiLanguage::En);
        assert!(serde_json::from_str::<UiLanguage>("\"system\"").is_err());
        Ok(())
    }

    // 覆盖：原生界面文案默认完整，部分字段反序列化时其余字段保持默认。
    #[test]
    fn ui_labels_defaults_and_partial_parse() -> anyhow::Result<()> {
        let labels = UiLabels::default();
        assert!(!labels.tray_show_control.is_empty());
        assert_eq!(
            UiLabels::format_template("{title} - closed", "{title}", "Pet"),
            "Pet - closed"
        );
        let parsed: UiLabels = serde_json::from_str(r#"{"tray_quit":"退出"}"#)?;
        assert_eq!(parsed.tray_quit, "退出");
        assert_eq!(parsed.tray_show_control, labels.tray_show_control);
        Ok(())
    }

    // 覆盖：运行中插件视图包含形态与窗口状态，JSON 字段使用 snake_case。
    #[test]
    fn running_plugin_view_serializes_window_state() -> anyhow::Result<()> {
        let view = RunningPluginView {
            plugin_id: PluginId::parse("local.demo")?,
            title: "Demo".to_string(),
            mode: PluginMode::Solo,
            is_weblet: false,
            state: InstanceState::Ready,
            started_at: Some(123),
            preset_id: None,
            solo_window: Some(SoloWindowState::default()),
            devtools_open: true,
            memory_bytes: Some(4096),
        };
        let value = serde_json::to_value(&view)?;
        assert_eq!(value["mode"], "solo");
        assert_eq!(value["is_weblet"], false);
        assert_eq!(value["started_at"], 123);
        assert_eq!(value["devtools_open"], true);
        assert_eq!(value["memory_bytes"], 4096);
        assert_eq!(value["solo_window"]["opacity"], 1.0);
        let parsed: RunningPluginView = serde_json::from_value(value)?;
        assert_eq!(parsed, view);
        Ok(())
    }
}
