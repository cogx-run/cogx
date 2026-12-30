use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::control::StartupTarget;
use super::identifiers::WorkspaceId;

/// 全局工作区登记表里的一行记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceRecord {
    /// 工作区短 ID（`w-` 加两位 base36）。
    pub workspace_id: WorkspaceId,
    /// 用户可见的工作区名称，默认取目录名。
    #[serde(default)]
    pub name: String,
    /// 规范化后的绝对路径。
    #[serde(default)]
    pub path: String,
    /// 最近一次打开时间（Unix 毫秒）。
    #[serde(default)]
    pub last_opened_at: Option<i64>,
}

/// 单个文件后缀的打开规则。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FileOpenRule {
    /// 文件后缀（小写、带点，例如 `.html`）。
    pub extension: String,
    /// 是否为固定内置预览后缀；固定规则始终存在且不可关闭预览。
    #[serde(default)]
    pub fixed: bool,
    /// 是否使用 CogX 内置预览。
    #[serde(default)]
    pub preview: bool,
    /// 该后缀使用的打开方式启动器标识列表。
    #[serde(default)]
    pub launchers: Vec<String>,
}

/// 固定预览后缀：HTML 原生支持的图片、音视频与文本/代码格式，始终存在且默认启用 CogX 预览。
pub const FIXED_PREVIEW_EXTENSIONS: &[&str] = &[
    ".html",
    ".htm",
    ".png",
    ".jpg",
    ".jpeg",
    ".gif",
    ".webp",
    ".bmp",
    ".ico",
    ".svg",
    ".avif",
    ".mp3",
    ".wav",
    ".ogg",
    ".m4a",
    ".flac",
    ".aac",
    ".mp4",
    ".webm",
    ".ogv",
    ".mov",
    ".txt",
    ".md",
    ".markdown",
    ".json",
    ".xml",
    ".csv",
    ".log",
    ".yaml",
    ".yml",
    ".toml",
    ".ini",
    ".css",
    ".scss",
    ".less",
    ".js",
    ".mjs",
    ".cjs",
    ".ts",
    ".tsx",
    ".jsx",
    ".vue",
    ".py",
    ".rs",
    ".go",
    ".java",
    ".kt",
    ".c",
    ".h",
    ".cpp",
    ".hpp",
    ".cs",
    ".sh",
    ".bash",
    ".ps1",
    ".bat",
    ".cmd",
    ".sql",
    ".graphql",
    ".env",
    ".conf",
    ".cfg",
    ".properties",
    ".tex",
    ".srt",
    ".vtt",
];

/// 工作区文件打开方式配置：通用打开方式、目录打开方式与按后缀配置的文件打开方式。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct FileOpenPreferences {
    /// 通用打开方式：可同时打开文件与目录的启动器标识；对具体文件按后缀能力过滤。
    pub default_launchers: Vec<String>,
    /// 目录打开方式：目录右键菜单中列出的启动器标识。
    pub directory_launchers: Vec<String>,
    /// 按后缀配置的规则列表；固定预览后缀始终存在且默认启用预览。
    pub rules: Vec<FileOpenRule>,
}

impl Default for FileOpenPreferences {
    fn default() -> Self {
        let mut rules: Vec<FileOpenRule> = Vec::with_capacity(FIXED_PREVIEW_EXTENSIONS.len());
        for extension in FIXED_PREVIEW_EXTENSIONS {
            rules.push(FileOpenRule {
                extension: (*extension).to_string(),
                fixed: true,
                preview: true,
                launchers: Vec::new(),
            });
        }
        Self {
            default_launchers: Vec::new(),
            directory_launchers: Vec::new(),
            rules,
        }
    }
}

/// 工作区偏好设置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct WorkspacePreferences {
    /// 应用更新后是否清空工作区内的插件授权记录。
    pub clear_auth_on_update: bool,
    /// “打开工作区”时同时使用的启动器标识列表。
    pub open_with: Vec<String>,
    /// 关闭工作区主窗时保留当前标签栏，下次启动工作区主窗时一并恢复。
    pub keep_tabs_on_close: bool,
    /// 随工作区主窗启动的插件或分屏预设目标列表。
    pub auto_start: Vec<StartupTarget>,
    /// 文件后缀预览与打开方式规则。
    pub file_open: FileOpenPreferences,
    /// 工作区选用的主题标识；为空表示无主题，使用 UI 默认外观。
    pub theme: String,
    /// 工作区主题时间表，由 Rust 统一调度。
    pub theme_schedule: crate::contract::ThemeScheduleConfig,
}

impl Default for WorkspacePreferences {
    fn default() -> Self {
        Self {
            clear_auth_on_update: true,
            open_with: vec!["explorer".to_string()],
            keep_tabs_on_close: true,
            auto_start: Vec::new(),
            file_open: FileOpenPreferences::default(),
            theme: String::new(),
            theme_schedule: crate::contract::ThemeScheduleConfig::default(),
        }
    }
}

/// 主窗位置与尺寸。
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct MainWindowState {
    /// 窗口左上角横坐标。
    pub x: f64,
    /// 窗口左上角纵坐标。
    pub y: f64,
    /// 窗口宽度。
    pub w: f64,
    /// 窗口高度。
    pub h: f64,
    /// 是否最大化。
    pub maximized: bool,
}

/// 工作区 `.cogx/workspace.json` 的元数据。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct WorkspaceMeta {
    /// 工作区首次创建时间（Unix 毫秒）。
    pub created_at: i64,
    /// 工作区级偏好：更新清授权开关与外部编辑器。
    pub preferences: WorkspacePreferences,
    /// 主窗上次关闭时的状态；从未记录时为空。
    pub main_window: Option<MainWindowState>,
    /// 上次关闭工作区主窗时保存的标签栏快照；未开启保留标签时为空。
    pub tabs: Vec<WorkspaceTabView>,
    /// 独立 Dock 窗口上次关闭时的位置尺寸；从未记录时为空。
    pub dock_window: Option<MainWindowState>,
}

/// 工作区资源管理器单条目录项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceFileEntry {
    /// 相对工作区根的路径，使用 `/` 分隔。
    pub path: String,
    /// 条目名称。
    pub name: String,
    /// 是否为目录。
    pub is_directory: bool,
    /// 文件字节数；目录为空。
    pub size: Option<u64>,
    /// 最后修改时间（Unix 毫秒）；目录为空。
    pub modified: Option<i64>,
}

/// `workspace.files.list` 响应：单层目录列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceFileListResult {
    /// 当前目录的条目，目录在前、文件在后按名称升序。
    pub entries: Vec<WorkspaceFileEntry>,
    /// 是否因超过条目上限被截断。
    pub truncated: bool,
}

/// 工作区文件只读预览类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WorkspaceFilePreviewKind {
    /// 文本或代码。
    Text,
    /// 图片 data URL。
    Image,
    /// HTML 文本，由前端沙箱 iframe 渲染并禁用脚本。
    Html,
    /// 音频 data URL，由前端 audio 元素播放。
    Audio,
    /// 视频 data URL，由前端 video 元素播放。
    Video,
    /// 二进制、超出预览上限或已关闭预览，只显示占位与打开方式。
    Unsupported,
}

/// `workspace.files.read` 响应：只读预览结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceFilePreviewResult {
    /// 预览类型。
    pub kind: WorkspaceFilePreviewKind,
    /// 文本内容或图片 data URL；不支持时为空。
    pub content: String,
    /// 文件字节数。
    pub size: u64,
    /// 该后缀生效的打开方式启动器标识列表：通用打开方式在前，后缀规则在后。
    #[serde(default)]
    pub openers: Vec<String>,
}

/// 工作区文件搜索命中类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WorkspaceFileSearchKind {
    /// 文件名或路径命中。
    Name,
    /// 文件内容命中。
    Content,
}

/// `workspace.files.search` 单条命中。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceFileSearchHit {
    /// 相对工作区根的路径，使用 `/` 分隔。
    pub path: String,
    /// 文件名称。
    pub name: String,
    /// 命中类型。
    pub kind: WorkspaceFileSearchKind,
    /// 内容命中时的行号（从 1 开始）；文件名命中为空。
    pub line: Option<u32>,
    /// 内容命中时的行片段；文件名命中为空。
    pub snippet: String,
}

/// `workspace.files.search` 响应：文件名与文本内容搜索命中。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceFileSearchResult {
    /// 命中列表。
    pub hits: Vec<WorkspaceFileSearchHit>,
    /// 是否因达到数量或扫描上限被截断。
    pub truncated: bool,
}

/// 工作区标签页类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WorkspaceTabKind {
    /// 文件标签：由 Rust 解析渲染处理器。
    File,
    /// 插件标签：对应运行中的 Dock 形态插件。
    Plugin,
    /// 分屏预设标签：对应嵌入式运行预设。
    Preset,
}

/// 工作区标签页视图：由 Rust 维护并通过 `workspace-tabs` 推送。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceTabView {
    /// 标签页唯一标识：`file:<path>` / `plugin:<plugin_id>` / `preset:<preset_id>`。
    pub tab_id: String,
    /// 标签页类型。
    pub kind: WorkspaceTabKind,
    /// 展示标题。
    pub title: String,
    /// 文件标签的相对路径；其他类型为空。
    pub path: Option<String>,
    /// 插件标签的插件标识；其他类型为空。
    pub plugin_id: Option<String>,
    /// 预设标签的预设标识；其他类型为空。
    pub preset_id: Option<String>,
    /// 负责渲染与编辑的处理器标识：内置预览为 `builtin.preview`，插件/预设为 `builtin.plugin` / `builtin.preset`。
    pub renderer: String,
    /// 是否具备编辑能力；内置只读预览为 false。
    pub editable: bool,
}

/// 工作区标签页列表与当前激活项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceTabsResult {
    /// 当前工作区的全部标签页，按打开顺序排列。
    pub tabs: Vec<WorkspaceTabView>,
    /// 当前激活的标签页标识；没有标签时为空。
    pub active_tab_id: Option<String>,
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::MainWindowState;
    use super::WorkspaceMeta;
    use super::WorkspacePreferences;
    use super::WorkspaceRecord;
    use crate::contract::identifiers::WorkspaceId;

    // 覆盖：工作区记录只给短 ID 时，其余可选字段落默认值。
    #[test]
    fn workspace_record_defaults_missing_optional_fields() -> anyhow::Result<()> {
        let record: WorkspaceRecord = serde_json::from_str("{\"workspace_id\":\"w-00\"}")?;
        assert_eq!(record.workspace_id, WorkspaceId::parse("w-00")?);
        assert_eq!(record.name, "");
        assert_eq!(record.path, "");
        assert_eq!(record.last_opened_at, None);

        let value = serde_json::to_value(&record)?;
        assert_eq!(
            value,
            serde_json::json!({
                "workspace_id": "w-00",
                "name": "",
                "path": "",
                "last_opened_at": null
            })
        );
        Ok(())
    }

    // 覆盖：完整工作区记录 JSON 往返一致。
    #[test]
    fn workspace_record_round_trips() -> anyhow::Result<()> {
        let json = r#"{
            "workspace_id": "w-0a",
            "name": "我的工作区",
            "path": "/abs/path",
            "last_opened_at": 1765584000123
        }"#;
        let record: WorkspaceRecord = serde_json::from_str(json)?;
        assert_eq!(record.name, "我的工作区");
        assert_eq!(record.path, "/abs/path");
        assert_eq!(record.last_opened_at, Some(1765584000123));
        let reparsed: WorkspaceRecord = serde_json::from_str(&serde_json::to_string(&record)?)?;
        assert_eq!(reparsed, record);
        Ok(())
    }

    // 覆盖：缺少或非法的 workspace_id 直接反序列化失败。
    #[test]
    fn workspace_record_requires_workspace_id() {
        let result = serde_json::from_str::<WorkspaceRecord>("{\"name\":\"x\"}");
        assert!(result.is_err());
        let result = serde_json::from_str::<WorkspaceRecord>("{\"workspace_id\":\"bad\"}");
        assert!(result.is_err());
    }

    // 覆盖：空对象补齐完整工作区元数据默认值。
    #[test]
    fn workspace_meta_defaults_full_object() -> anyhow::Result<()> {
        let meta: WorkspaceMeta = serde_json::from_str("{}")?;
        assert_eq!(meta, WorkspaceMeta::default());
        assert_eq!(meta.created_at, 0);
        assert!(meta.preferences.clear_auth_on_update);
        assert_eq!(meta.main_window, None);
        Ok(())
    }

    // 覆盖：部分字段缺失时保留已有字段并补齐其余默认值；旧文件里的多余字段被忽略。
    #[test]
    fn workspace_meta_keeps_present_fields_and_defaults_rest() -> anyhow::Result<()> {
        let json = r##"{
            "theme_color": "#4f8cff",
            "created_at": 1765584000123,
            "preferences": { "clear_auth_on_update": false, "open_with": ["cursor"], "keep_tabs_on_close": true },
            "main_window": { "w": 1024, "h": 720, "maximized": true }
        }"##;
        let meta: WorkspaceMeta = serde_json::from_str(json)?;
        assert_eq!(meta.created_at, 1765584000123);
        assert!(!meta.preferences.clear_auth_on_update);
        assert_eq!(meta.preferences.open_with, vec!["cursor".to_string()]);
        assert!(meta.preferences.keep_tabs_on_close);
        assert!(meta.tabs.is_empty());
        assert!(meta.dock_window.is_none());
        let main_window = meta.main_window;
        assert!(main_window.is_some());
        if let Some(window) = main_window {
            assert_eq!(window.x, 0.0);
            assert_eq!(window.y, 0.0);
            assert_eq!(window.w, 1024.0);
            assert_eq!(window.h, 720.0);
            assert!(window.maximized);
        }
        Ok(())
    }

    // 覆盖：完整工作区元数据 JSON 往返一致。
    #[test]
    fn workspace_meta_round_trips_through_json() -> anyhow::Result<()> {
        let meta = WorkspaceMeta {
            created_at: 1765584000123,
            preferences: WorkspacePreferences {
                clear_auth_on_update: false,
                open_with: vec!["explorer".to_string(), "vscode".to_string()],
                keep_tabs_on_close: true,
                auto_start: Vec::new(),
                file_open: crate::contract::FileOpenPreferences::default(),
                theme: "local.dark".to_string(),
                theme_schedule: crate::contract::ThemeScheduleConfig {
                    enabled: true,
                    rules: vec![crate::contract::ThemeScheduleRule {
                        start: "08:00".to_string(),
                        end: "18:00".to_string(),
                        theme: "local.dark".to_string(),
                    }],
                },
            },
            main_window: Some(MainWindowState {
                x: 10.0,
                y: 20.0,
                w: 1024.0,
                h: 720.0,
                maximized: false,
            }),
            tabs: Vec::new(),
            dock_window: None,
        };
        let reparsed: WorkspaceMeta = serde_json::from_str(&serde_json::to_string(&meta)?)?;
        assert_eq!(reparsed, meta);
        Ok(())
    }
}
