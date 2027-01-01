// 快捷键契约：绑定行、可绑定事件目录与冲突状态，供宿主 API 与前端快捷键管理页共用。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use super::identifiers::PluginId;

/// 快捷键作用域：全局（系统层注册）或应用内（窗口聚焦时匹配）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ShortcutScope {
    /// 全局快捷键：由 Rust 向操作系统注册并分发。
    Global,
    /// 应用内快捷键：只在对应宿主窗口聚焦时由窗口脚本匹配。
    InApp,
}

impl ShortcutScope {
    /// 生成物与文档使用的面名称。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::InApp => "in_app",
        }
    }
}

/// 一行快捷键绑定：一个组合键同时触发一组事件；组合键为空表示尚未绑定的占位行或已清除快捷键的行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ShortcutBinding {
    /// 归一化后的组合键文本，例如 `Mod+Shift+E`、`Ctrl+Alt+Space`；空字符串表示未绑定组合键。
    pub accelerator: String,
    /// 同时触发的事件标识列表；按列表顺序依次执行；非空组合键行至少需要一个事件。
    #[serde(default)]
    pub events: Vec<String>,
    /// 是否启用；停用行不注册系统热键，应用内也不参与匹配。
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

// 绑定行默认启用；仅在外部 JSON 未写 enabled 时兜底。
fn default_enabled() -> bool {
    true
}

/// 可绑定事件目录中的一项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ShortcutEventView {
    /// 事件标识：宿主动作 `host.<域>.<动作>`、工作区动作 `workspace.<域>.<动作>`、插件事件 `plugin:<插件标识>:<快捷键 id>`。
    pub id: String,
    /// 事件所属作用域。
    pub scope: ShortcutScope,
    /// 事件分组：`host`（宿主动作） / `workspace`（工作区主窗动作） / `plugin`（插件声明）。
    pub group: String,
    /// 展示标题；宿主与工作区事件为中文兜底文案，插件事件取插件声明标题。
    pub title: String,
    /// 一句话描述。
    pub description: String,
    /// 推荐快捷键；只作占位提示，不自动生效。
    pub recommended: Option<String>,
    /// 声明该事件的插件标识；宿主与工作区事件为空。
    pub plugin_id: Option<PluginId>,
    /// 声明该事件的插件展示名；宿主与工作区事件为空。
    pub plugin_name: Option<String>,
}

/// 全局快捷键运行时冲突：保存合法但系统注册失败（被占用或平台不支持）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ShortcutConflictView {
    /// 注册失败的组合键。
    pub accelerator: String,
    /// 失败原因：`occupied`（被其它软件占用或系统拒绝） / `unsupported`（平台不支持）。
    pub reason: String,
}

/// `shortcut.list` / `shortcut.update` / `shortcut.reset` 的返回：当前完整绑定与事件目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ShortcutListResult {
    /// 全局快捷键绑定行。
    pub global: Vec<ShortcutBinding>,
    /// 应用内快捷键绑定行（当前为工作区主窗）。
    pub in_app: Vec<ShortcutBinding>,
    /// 可绑定事件目录。
    pub events: Vec<ShortcutEventView>,
    /// 全局热键注册冲突状态；仅由宿主处理器填充。
    pub conflicts: Vec<ShortcutConflictView>,
}

/// `shortcut.update` 入参：可只更新其中一组；至少传一组。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ShortcutUpdateParams {
    /// 替换整组全局快捷键绑定行；未传保持不变。
    #[serde(default)]
    #[ts(optional)]
    pub global: Option<Vec<ShortcutBinding>>,
    /// 替换整组应用内快捷键绑定行；未传保持不变。
    #[serde(default)]
    #[ts(optional)]
    pub in_app: Option<Vec<ShortcutBinding>>,
}
