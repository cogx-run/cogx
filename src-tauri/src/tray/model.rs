//! 托盘菜单模型：工作区/挂件只读条目、动作枚举与菜单标识解析。

use crate::window::WindowContext;

/// 托盘图标与菜单固定标识。
pub(super) const TRAY_ID: &str = "cogx-tray";
/// 菜单项：显示/聚焦控制中心。
pub(super) const MENU_SHOW_CONTROL: &str = "show-control";
/// 菜单项：显示全部 Solo 挂件。
pub(super) const MENU_SHOW_ALL: &str = "solos:show-all";
/// 菜单项：隐藏全部 Solo 挂件。
pub(super) const MENU_HIDE_ALL: &str = "solos:hide-all";
/// 菜单项：关闭全部挂件鼠标穿透。
pub(super) const MENU_CLEAR_CLICK: &str = "solos:clear-click";
/// 菜单项：退出整个应用。
pub(super) const MENU_QUIT: &str = "quit";
/// 分隔符或禁用项占位标识。
pub(super) const MENU_NOOP: &str = "noop";

/// 一条托盘菜单事件解析后的动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    /// 显示/聚焦控制中心窗口。
    ShowControl,
    /// 打开/聚焦指定工作区。
    OpenWorkspace(String),
    /// 显示全部 Solo 挂件。
    ShowAllSolos,
    /// 隐藏全部 Solo 挂件。
    HideAllSolos,
    /// 关闭全部挂件的鼠标穿透，让用户能重新点回窗口。
    ClearClickThrough,
    /// 显示指定插件域的挂件。
    SoloShow(String),
    /// 隐藏指定插件域的挂件。
    SoloHide(String),
    /// 切换指定挂件的置顶状态。
    SoloTopToggle(String),
    /// 切换指定挂件的鼠标穿透状态。
    SoloClickToggle(String),
    /// 关闭指定挂件的 Solo 窗口。
    SoloClose(String),
    /// 退出整个应用。
    Quit,
    /// 分隔符、禁用项或未知标识。
    Unknown,
}

/// 托盘菜单所需的只读工作区条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TrayWorkspace {
    /// 工作区短 ID。
    pub(super) workspace_id: String,
    /// 工作区显示名。
    pub(super) name: String,
    /// 当前是否已打开。
    pub(super) open: bool,
}

/// 托盘菜单所需的只读挂件条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TraySolo {
    /// 挂件实例的插件域。
    pub(super) domain: String,
    /// 挂件窗口标题。
    pub(super) title: String,
    /// 是否置顶。
    pub(super) always_on_top: bool,
    /// 是否开启鼠标穿透。
    pub(super) click_through: bool,
    /// 当前是否可见。
    pub(super) visible: bool,
}

/// 托盘菜单模型：纯数据，便于计算刷新指纹与单测。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct TrayModel {
    /// 工作区条目列表。
    pub(super) workspaces: Vec<TrayWorkspace>,
    /// Solo 挂件条目列表。
    pub(super) solos: Vec<TraySolo>,
}

impl TrayModel {
    /// 生成用于判断托盘菜单是否需要重建的指纹字符串。
    pub(super) fn fingerprint(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        for workspace in &self.workspaces {
            parts.push(format!(
                "w:{}:{}:{}",
                workspace.workspace_id, workspace.name, workspace.open
            ));
        }
        for solo in &self.solos {
            parts.push(format!(
                "s:{}:{}:{}:{}:{}",
                solo.domain, solo.title, solo.always_on_top, solo.click_through, solo.visible
            ));
        }
        parts.join("|")
    }
}

/// 解析菜单项标识为动作；格式固定，便于纯单测。
pub(super) fn parse_menu_id(id: &str) -> TrayAction {
    if id == MENU_SHOW_CONTROL {
        return TrayAction::ShowControl;
    }
    if id == MENU_SHOW_ALL {
        return TrayAction::ShowAllSolos;
    }
    if id == MENU_HIDE_ALL {
        return TrayAction::HideAllSolos;
    }
    if id == MENU_CLEAR_CLICK {
        return TrayAction::ClearClickThrough;
    }
    if id == MENU_QUIT {
        return TrayAction::Quit;
    }
    if let Some(rest) = id.strip_prefix("workspace:") {
        if !rest.is_empty() {
            return TrayAction::OpenWorkspace(rest.to_string());
        }
        return TrayAction::Unknown;
    }
    if let Some(rest) = id.strip_prefix("solo:") {
        let mut pieces = rest.rsplitn(2, ':');
        let action = pieces.next().unwrap_or_default();
        let domain = pieces.next().unwrap_or_default();
        if domain.is_empty() {
            return TrayAction::Unknown;
        }
        return match action {
            "show" => TrayAction::SoloShow(domain.to_string()),
            "hide" => TrayAction::SoloHide(domain.to_string()),
            "toggle-top" => TrayAction::SoloTopToggle(domain.to_string()),
            "toggle-click" => TrayAction::SoloClickToggle(domain.to_string()),
            "close" => TrayAction::SoloClose(domain.to_string()),
            _ => TrayAction::Unknown,
        };
    }
    TrayAction::Unknown
}

/// 生成工作区菜单项标识。
pub(super) fn workspace_menu_id(workspace_id: &str) -> String {
    format!("workspace:{workspace_id}")
}

/// 生成挂件菜单项标识。
pub(super) fn solo_menu_id(domain: &str, action: &str) -> String {
    format!("solo:{domain}:{action}")
}

/// 从窗口上下文组装托盘模型：工作区按登记顺序、挂件按域排序。
pub(super) fn build_model(context: &WindowContext) -> TrayModel {
    let (workspaces, mut solos) = context
        .server
        .core
        .call_blocking(|core| {
            let mut workspaces: Vec<TrayWorkspace> = Vec::new();
            if let Ok(list) = core.list_workspaces() {
                for workspace in list {
                    workspaces.push(TrayWorkspace {
                        workspace_id: workspace.workspace_id.as_str().to_string(),
                        name: workspace.name,
                        open: workspace.open,
                    });
                }
            }
            let mut solos: Vec<TraySolo> = Vec::new();
            for entry in core.solo_windows() {
                solos.push(TraySolo {
                    domain: entry.domain,
                    title: entry.title,
                    always_on_top: entry.always_on_top,
                    click_through: entry.click_through,
                    visible: entry.visible,
                });
            }
            (workspaces, solos)
        })
        .unwrap_or_default();
    solos.sort_by(|left, right| left.domain.cmp(&right.domain));
    TrayModel { workspaces, solos }
}
