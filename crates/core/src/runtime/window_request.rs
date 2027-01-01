//! 窗口请求类型：宿主 API、托盘与启动流程向窗口层提交的操作指令。

use std::path::PathBuf;

use crate::contract::DetailKind;
use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::PresetId;
use crate::contract::SoloMeta;
use crate::contract::WebletMeta;
use crate::contract::WorkspaceId;
use crate::identity::SoloWindowRuntime;

/// 宿主窗口操作请求：由宿主 API、托盘与启动流程发出，窗口层异步消费。
#[derive(Debug, Clone, PartialEq)]
pub enum WindowRequest {
    /// 打开（或聚焦）指定工作区的主窗。
    OpenWorkspace {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 工作区名称。
        name: String,
    },
    /// 关闭指定工作区的主窗。
    CloseWorkspace {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
    },
    /// 打开（或聚焦）Solo 插件独立窗口。
    OpenSolo {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 插件标识。
        plugin_id: PluginId,
        /// 插件名，用于生成窗口标签。
        plugin_name: PluginName,
        /// 插件域（窗口 URL 的主机名）。
        domain: String,
        /// 窗口标题。
        title: String,
        /// 工作区根目录，用于读写 `.cogx/state/<plugin_id>.json`。
        workspace_root: PathBuf,
        /// 首次启动的尺寸与外观预设。
        solo: SoloMeta,
        /// Weblet 声明；为空表示普通 Solo 窗口。
        weblet: Option<WebletMeta>,
        /// 本次实例启动代际，供窗口销毁清理与故障看护识别过期事件。
        launch_id: u64,
    },
    /// 关闭指定插件域的 Solo/Weblet 窗口。
    CloseSolo {
        /// 插件域，用于窗口不存在时兜底清理。
        domain: String,
        /// 目标窗口标签；实例已结束而窗口仍存在时按标签直接关闭。
        window_label: String,
    },
    /// 把 Solo/Weblet 窗口拉回主显示器中央并写回位置状态。
    CenterSolo {
        /// 目标窗口运行态快照。
        window: SoloWindowRuntime,
    },
    /// 打开（或聚焦）独立分屏预设窗口。
    OpenPresets {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 预设短 ID。
        preset_id: PresetId,
        /// 窗口标题使用的预设名称。
        title: String,
    },
    /// 关闭指定独立分屏预设窗口。
    ClosePresets {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 预设短 ID。
        preset_id: PresetId,
    },
    /// 打开（或聚焦）独立详情窗口：插件详情、分屏预设编辑或说明书。
    OpenDetail {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 详情类型。
        kind: DetailKind,
        /// 目标标识：插件标识、预设短 ID、主题或 UI 标识；新建预设为空。
        target_id: String,
        /// 窗口标题（已包含工作区名）。
        title: String,
    },
    /// 在独立预览窗口打开工作区文件。
    OpenFilePreview {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 相对工作区根的文件路径。
        path: String,
        /// 窗口标题使用的文件名称。
        title: String,
    },
    /// 打开（或聚焦）独立 Dock 窗口。
    OpenDock {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
    },
    /// 关闭独立 Dock 窗口。
    CloseDock {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
    },
    /// 实时应用独立 Dock 窗口外观（系统标题栏与透明背景）。
    ApplyDockAppearance {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 是否显示系统标题栏与边框。
        titlebar: bool,
        /// 是否启用透明背景。
        transparent: bool,
    },
    /// 聚焦分屏预设：独立窗聚焦窗口，寄生窗聚焦主窗并推送切视图事件。
    FocusPreset {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 预设短 ID。
        preset_id: PresetId,
    },
    /// 用系统浏览器打开已校验的外部地址。
    OpenExternalUrl {
        /// 已校验的 http/https 地址。
        url: String,
    },
    /// 打开（或聚焦）控制中心窗口；定位数据由 `view.settings_requested` 推送单独携带。
    OpenControl,
    /// 请求窗口层对指定标签的窗口调用系统拖动。
    StartDragging {
        /// 目标窗口标签（仅 Solo 窗口会收到）。
        window_label: String,
    },
    /// 打开一张通知卡窗。
    OpenNotification {
        /// 通知编号，同时用于记录定位与窗口标签。
        notification_id: String,
        /// 发出通知的工作区。
        workspace_id: WorkspaceId,
        /// 发出通知的插件。
        plugin_id: PluginId,
        /// 通知标题（插件决定）。
        title: String,
        /// 通知正文（插件决定）。
        body: String,
        /// 宿主追加的来源标注（工作区 + 插件）。
        source_label: String,
        /// 宿主发起的通知语义键；插件通知为空。
        host_kind: Option<String>,
    },
    /// 关闭指定通知卡窗。
    CloseNotification {
        /// 通知编号。
        notification_id: String,
    },
    /// 打开确认浮窗并等待用户应答。
    OpenConfirm {
        /// 确认请求编号。
        request_id: String,
        /// 发起确认的工作区。
        workspace_id: WorkspaceId,
        /// 发起确认的插件。
        plugin_id: PluginId,
        /// 弹窗标题（插件决定）。
        title: String,
        /// 弹窗正文（插件决定）。
        message: String,
        /// 确认按钮文案。
        confirm_text: String,
        /// 取消按钮文案。
        cancel_text: String,
        /// 右下角来源标注（工作区 + 插件）。
        source_label: String,
        /// 宿主发起的确认语义键；插件确认为空。
        host_kind: Option<String>,
    },
    /// 关闭指定确认浮窗。
    CloseConfirm {
        /// 确认请求编号。
        request_id: String,
    },
    /// 关闭指定故障弹窗。
    CloseFaultDialog {
        /// 故障弹窗编号。
        fault_id: String,
    },
    /// 聚焦发出通知的插件窗口；插件未运行时不创建新窗口。
    FocusPlugin {
        /// 所属工作区。
        workspace_id: WorkspaceId,
        /// 插件标识。
        plugin_id: PluginId,
        /// 插件域，用于查找 Solo 窗口。
        domain: String,
    },
    /// 打开插件的授权提示窗。
    OpenAuthPrompt {
        /// 目标工作区短 ID。
        workspace_id: WorkspaceId,
        /// 请求授权的插件标识。
        plugin_id: PluginId,
    },
    /// 关闭指定授权提示窗。
    CloseAuthDialog {
        /// 授权窗标签。
        window_label: String,
    },
    /// 打开存储配额将满提示窗。
    OpenQuotaWarning {
        /// 目标工作区短 ID。
        workspace_id: WorkspaceId,
        /// 触发配额提示的插件标识。
        plugin_id: PluginId,
        /// 当前已用字节数。
        used_bytes: u64,
        /// 当前配额字节数。
        quota_bytes: u64,
    },
    /// 打开指定窗口当前 Webview 的开发人员工具。
    OpenDevTools {
        /// 目标窗口标签。
        window_label: String,
    },
    /// 关闭指定宿主窗口（文件预览、详情等按标签定位的单例窗口）。
    CloseHostWindow {
        /// 目标窗口标签。
        window_label: String,
    },
    /// 打开（或复用并导航）指定显示器的壁纸窗口。
    OpenWallpaper {
        /// 所属工作区短 ID。
        workspace_id: WorkspaceId,
        /// 显示器稳定标识。
        display_id: String,
        /// 窗口标题（无边框窗口不可见，仅作系统标识）。
        title: String,
        /// 壁纸窗口目标：插件页面或分屏预设页面。
        target: WallpaperWindowTarget,
    },
    /// 关闭指定显示器上的壁纸窗口。
    CloseWallpaper {
        /// 壁纸窗口标签（按显示器固定）。
        window_label: String,
    },
    /// 插件可用事件变化后重新同步全局快捷键：只注册仍可用事件的绑定行并推送最新列表。
    SyncShortcuts,
}

/// 壁纸窗口目标：普通插件页或分屏预设宿主页。
#[derive(Debug, Clone, PartialEq)]
pub enum WallpaperWindowTarget {
    /// 插件壁纸：直接加载插件域页面。
    Plugin {
        /// 插件标识。
        plugin_id: PluginId,
        /// 插件域（窗口 URL 主机名）。
        domain: String,
        /// 实例启动代际，供页面加载故障看护校验。
        launch_id: u64,
    },
    /// 分屏预设壁纸：加载宿主 presets.html 的壁纸模式页面。
    Preset {
        /// 预设短 ID。
        preset_id: PresetId,
    },
}
