// 启动器管理宿主 API 请求参数：列出、扫描、手动添加、更新、删除与打开。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

/// `launcher.add` 请求：手动添加启动器。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct LauncherAddParams {
    /// 目标路径：`.lnk`、`.exe`、`.app` 或目录。
    pub path: String,
    /// 自定义显示名称；缺省取文件名。
    #[serde(default)]
    #[ts(optional)]
    pub name: Option<String>,
}

/// `launcher.update` 请求：只更新传入字段。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct LauncherUpdateParams {
    /// 目标启动器标识。
    pub launcher_id: String,
    /// 新的显示名称；不传表示不改。
    #[serde(default)]
    #[ts(optional)]
    pub name: Option<String>,
    /// 新的图标路径或地址；空字符串表示清空。
    #[serde(default)]
    #[ts(optional)]
    pub icon: Option<String>,
    /// 新的参数模板。
    #[serde(default)]
    #[ts(optional)]
    pub args: Option<String>,
    /// 是否可打开目录或工作区。
    #[serde(default)]
    #[ts(optional)]
    pub open_directory: Option<bool>,
    /// 可打开的文件后缀列表；空列表表示不能打开文件。
    #[serde(default)]
    #[ts(optional)]
    pub open_files: Option<Vec<String>>,
}

/// `launcher.delete` 请求：按标识删除启动器。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct LauncherIdParams {
    /// 目标启动器标识。
    pub launcher_id: String,
}

/// `launcher.open` 请求：用指定启动器打开目录或文件。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct LauncherOpenParams {
    /// 目标启动器标识。
    pub launcher_id: String,
    /// 待打开的目录或文件绝对路径。
    pub path: String,
}
