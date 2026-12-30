use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use ts_rs::TS;

/// 启动器来源：内置、系统扫描或手动添加。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LauncherSource {
    /// 内置系统应用（文件管理器、终端与常用编辑器）。
    Builtin,
    /// Windows 开始菜单快捷方式或商店应用。
    StartMenu,
    /// Windows 注册表卸载项。
    Registry,
    /// Steam 游戏库。
    Steam,
    /// macOS 应用程序目录。
    Applications,
    /// 用户手动添加。
    Manual,
}

/// 启动器目标类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LauncherKind {
    /// 内置启动器。
    Builtin,
    /// 可执行文件。
    Exe,
    /// Windows 快捷方式。
    Lnk,
    /// macOS 应用包。
    App,
    /// 目录（以系统文件管理器打开该目录）。
    Directory,
    /// Windows 商店应用。
    Uwp,
    /// Linux 桌面入口。
    Desktop,
}

/// 启动器视图：内置项、系统扫描项与手动添加项统一结构。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LauncherView {
    /// 启动器标识；内置项使用固定标识，其余为 `<来源>.<哈希>`。
    pub launcher_id: String,
    /// 展示名称。
    pub name: String,
    /// 图标路径或地址；为空时界面显示通用图标。
    pub icon: Option<String>,
    /// 启动目标：可执行文件路径、应用包路径、UWP AppID 或内置标识。
    pub target: String,
    /// 附加参数模板；`{path}` 会替换为待打开路径，未写占位符时把路径追加到末尾。
    pub args: String,
    /// 来源列表：同一程序可被多个来源命中，扫描时追加来源而不是整条重复。
    #[serde(deserialize_with = "deserialize_launcher_sources", alias = "source")]
    pub sources: Vec<LauncherSource>,
    /// 目标类型。
    pub kind: LauncherKind,
    /// 是否可用于打开目录或工作区。
    pub open_directory: bool,
    /// 可打开的文件后缀列表；`["*"]` 表示任意文件，空列表表示不能打开文件。
    pub open_files: Vec<String>,
    /// 发布者（来自注册表或应用信息）。
    pub publisher: Option<String>,
    /// 版本号（来自注册表或应用信息）。
    pub version: Option<String>,
    /// 安装目录（来自注册表或应用信息）。
    pub install_dir: Option<String>,
}

// 兼容旧数据里的单来源字段 `source`，统一读成来源数组。
#[derive(Deserialize)]
#[serde(untagged)]
enum SourcesInput {
    One(LauncherSource),
    Many(Vec<LauncherSource>),
}

fn deserialize_launcher_sources<'de, D>(deserializer: D) -> Result<Vec<LauncherSource>, D::Error>
where
    D: Deserializer<'de>,
{
    let input = SourcesInput::deserialize(deserializer)?;
    Ok(match input {
        SourcesInput::One(value) => vec![value],
        SourcesInput::Many(values) => values,
    })
}
