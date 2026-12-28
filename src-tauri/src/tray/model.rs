//! 托盘菜单模型：工作区只读条目（与控制中心同序）、动作枚举与菜单标识解析。

use crate::window::WindowContext;

/// 托盘图标与菜单固定标识。
pub(super) const TRAY_ID: &str = "cogx-tray";
/// 菜单项：显示/聚焦控制中心。
pub(super) const MENU_SHOW_CONTROL: &str = "show-control";
/// 菜单项：退出整个应用。
pub(super) const MENU_QUIT: &str = "quit";
/// 分隔符或禁用项占位标识。
pub(super) const MENU_NOOP: &str = "noop";

/// 托盘一级菜单最多容纳的工作区数量；超出后其余工作区收进「更多」二级菜单。
pub(super) const TRAY_WORKSPACE_VISIBLE_LIMIT: usize = 8;

/// 一条托盘菜单事件解析后的动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    /// 显示/聚焦控制中心窗口。
    ShowControl,
    /// 打开/聚焦指定工作区。
    OpenWorkspace(String),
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

/// 托盘菜单模型：纯数据，便于计算刷新指纹与单测。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct TrayModel {
    /// 工作区条目列表，顺序与控制中心工作区管理一致。
    pub(super) workspaces: Vec<TrayWorkspace>,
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
        parts.join("|")
    }
}

/// 把工作区拆成一级直接展示与「更多」二级菜单两组；未超限时全部直接展示。
pub(super) fn split_tray_workspaces(
    workspaces: &[TrayWorkspace],
) -> (Vec<TrayWorkspace>, Vec<TrayWorkspace>) {
    if workspaces.len() <= TRAY_WORKSPACE_VISIBLE_LIMIT {
        return (workspaces.to_vec(), Vec::new());
    }
    let visible_count = TRAY_WORKSPACE_VISIBLE_LIMIT.saturating_sub(1);
    (
        workspaces[..visible_count].to_vec(),
        workspaces[visible_count..].to_vec(),
    )
}

/// 解析菜单项标识为动作；格式固定，便于纯单测。
pub(super) fn parse_menu_id(id: &str) -> TrayAction {
    if id == MENU_SHOW_CONTROL {
        return TrayAction::ShowControl;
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
    TrayAction::Unknown
}

/// 生成工作区菜单项标识。
pub(super) fn workspace_menu_id(workspace_id: &str) -> String {
    format!("workspace:{workspace_id}")
}

/// 从窗口上下文组装托盘模型：工作区保持登记顺序，与控制中心工作区管理一致。
pub(super) fn build_model(context: &WindowContext) -> TrayModel {
    let workspaces = context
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
            workspaces
        })
        .unwrap_or_default();
    TrayModel { workspaces }
}
