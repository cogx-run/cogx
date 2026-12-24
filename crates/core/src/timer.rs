//! 定时器队列：宿主内部调度与插件 `every`/`after`/`at` 共用同一套队列与时钟。
//!
//! 连续时钟域承载 `every`/`after`，墙上时钟域承载 `at`；到期收集时把错过的周期合并成一次回调。

use crate::contract::PageConnectionId;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;

mod queue;

pub use queue::TimerQueue;

/// 每个运行实例允许的最大定时器数量，超出返回 `TOO_MANY`。
pub const MAX_TIMERS_PER_INSTANCE: usize = 1024;

/// 定时器类型与参数；`Every`/`After` 走连续时钟，`At` 走墙上时钟。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerKind {
    /// 每 `ms` 毫秒触发一次。
    Every {
        /// 周期毫秒，必须大于 0。
        ms: u64,
    },
    /// `ms` 毫秒后触发一次。
    After {
        /// 延时毫秒，必须大于 0。
        ms: u64,
    },
    /// 绝对时刻触发一次（Unix 毫秒）。
    At {
        /// 目标墙上时间戳。
        time_ms: i64,
    },
}

/// 定时任务归属：插件页面连接或宿主内部调度任务。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimerOwner {
    /// 绑定到插件页面连接，到期回调推送到页面。
    Plugin {
        /// 绑定的页面连接。
        connection_id: PageConnectionId,
        /// 所属工作区。
        workspace_id: WorkspaceId,
        /// 所属插件。
        plugin_id: PluginId,
    },
    /// 宿主内部任务，不绑定页面连接。
    Internal,
}

impl TimerOwner {
    // 归属对应的连接编号；内部任务使用保留编号 0，与页面连接编号从 1 开始不冲突。
    fn connection_id(&self) -> PageConnectionId {
        match self {
            Self::Plugin { connection_id, .. } => *connection_id,
            Self::Internal => INTERNAL_CONNECTION_ID,
        }
    }
}

/// 内部调度任务使用的保留连接编号；真实页面连接编号从 1 开始。
const INTERNAL_CONNECTION_ID: PageConnectionId = PageConnectionId(0);

/// 到点回调载荷：由调度队列生成，交给宿主分发。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerFire {
    /// 页面本地生成的定时器编号，或内部调度任务编号。
    pub id: u64,
    /// 归属：插件页面连接或宿主内部任务。
    pub owner: TimerOwner,
    /// 所属调度域，用于配额与内部任务区分。
    pub domain: String,
    /// 触发时的墙上时间（Unix 毫秒）。
    pub now_ms: i64,
    /// `every` 为距上次触发时长，`after`/`at` 为距注册时长。
    pub elapsed_ms: u64,
    /// 被合并掉的触发次数，正常为 0。
    pub missed: u64,
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
