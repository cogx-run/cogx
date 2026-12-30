//! 工作区生命周期：统一导出启动计划与看护入口，查询/开关/管理拆分子模块。

use crate::contract::StartupEntry;

mod manage;
mod open;
mod query;

/// 启动流程的打开计划：随 CogX 启动的条目与是否显示控制中心。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupPlan {
    /// 已启用且按配置顺序排列的启动条目。
    pub entries: Vec<StartupEntry>,
    /// 启动偏好中是否勾选了启动控制中心。
    pub open_control_center: bool,
}
