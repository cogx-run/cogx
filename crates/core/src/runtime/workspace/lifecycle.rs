//! 工作区生命周期：统一导出启动计划与看护入口，查询/开关/管理拆分子模块。

use crate::contract::WorkspaceId;

mod manage;
mod open;
mod query;

/// 启动流程的打开计划：要打开的工作区顺序与是否显示控制中心。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupPlan {
    /// 按启动偏好计算出的工作区打开顺序。
    pub workspace_ids: Vec<WorkspaceId>,
    /// 本次启动是否需要展示控制中心窗口。
    pub show_control_window: bool,
}
