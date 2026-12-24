//! 定时器调度队列：纯数据与时间计算，不依赖线程与系统时钟。
//!
//! 连续时钟域承载 `every`/`after`，墙上时钟域承载 `at`；到期收集时把错过的周期合并成一次回调。

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::collections::HashMap;

use crate::contract::ErrorCode;
use crate::contract::PageConnectionId;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use crate::error::CogxError;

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

/// 最小堆条目：按到期时刻升序，`seq` 用于区分同一 deadline 的先后并排除已取消项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HeapItem {
    /// 到期时刻：连续堆用连续时钟毫秒，墙上堆用墙上时钟毫秒。
    deadline: u64,
    /// 注册序号：同一 deadline 时按先后排序，并用于定位已取消的记录。
    seq: u64,
}

impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .deadline
            .cmp(&self.deadline)
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// 队列内部记录：完整保存注册信息与两种时钟域的进度。
#[derive(Debug, Clone)]
struct TimerRecord {
    /// 队列内唯一序号，对应最小堆条目与活跃记录表的键。
    seq: u64,
    /// 插件侧定时器编号，或内部调度任务编号。
    id: u64,
    /// 归属：插件页面连接或宿主内部任务。
    owner: TimerOwner,
    /// 所属调度域，用于配额与内部任务区分。
    domain: String,
    /// 定时类型：every / after / at。
    kind: TimerKind,
    /// 连续时钟域的下一次到期时刻（毫秒）。
    continuous_deadline_ms: u64,
    /// 连续时钟域上次触发或注册时刻，用于计算 `elapsed`。
    last_continuous_ms: u64,
    /// 墙上时钟域到期时刻（仅 `At` 使用）。
    wall_deadline_ms: i64,
    /// 注册时的墙上时刻，用于 `At` 计算 `elapsed`。
    registered_wall_ms: i64,
}

/// 单线程调度队列：宿主定时服务在锁内调用，时间由调用方传入便于单测。
#[derive(Debug, Default)]
pub struct TimerQueue {
    /// 连续时钟堆（every/after）。
    continuous_heap: BinaryHeap<HeapItem>,
    /// 墙上时钟堆（at）。
    wall_heap: BinaryHeap<HeapItem>,
    /// 活跃记录：seq -> record。
    records: HashMap<u64, TimerRecord>,
    /// (连接, 页面定时器 id) -> seq，用于幂等替换与取消。
    id_index: HashMap<(PageConnectionId, u64), u64>,
    /// 连接 -> 该连接下的 seq 列表，连接断开时整批清理。
    connection_index: HashMap<PageConnectionId, Vec<u64>>,
    /// 实例域 -> 当前定时器数量。
    domain_counts: HashMap<String, usize>,
    /// 全局递增序号，保证堆条目唯一。
    next_seq: u64,
}

impl TimerQueue {
    /// 创建空调度队列。
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册定时器；同一连接同一 id 重复注册时替换旧记录（适配断线重连重放）。
    ///
    /// `now_continuous_ms` 为连续时钟毫秒，`now_wall_ms` 为墙上时钟毫秒。
    #[allow(clippy::too_many_arguments)]
    pub fn register(
        &mut self,
        connection_id: PageConnectionId,
        workspace_id: WorkspaceId,
        plugin_id: PluginId,
        domain: &str,
        id: u64,
        kind: TimerKind,
        now_continuous_ms: u64,
        now_wall_ms: i64,
    ) -> anyhow::Result<()> {
        let owner = TimerOwner::Plugin {
            connection_id,
            workspace_id,
            plugin_id,
        };
        self.insert_record(owner, domain, id, kind, now_continuous_ms, now_wall_ms)
    }

    /// 注册宿主内部定时任务；与插件定时器共用同一队列、时钟与心跳。
    pub fn register_internal(
        &mut self,
        domain: &str,
        id: u64,
        kind: TimerKind,
        now_continuous_ms: u64,
        now_wall_ms: i64,
    ) -> anyhow::Result<()> {
        self.insert_record(
            TimerOwner::Internal,
            domain,
            id,
            kind,
            now_continuous_ms,
            now_wall_ms,
        )
    }

    // 统一插入记录：校验参数、替换同键旧记录、写入堆与索引。
    fn insert_record(
        &mut self,
        owner: TimerOwner,
        domain: &str,
        id: u64,
        kind: TimerKind,
        now_continuous_ms: u64,
        now_wall_ms: i64,
    ) -> anyhow::Result<()> {
        match kind {
            TimerKind::Every { ms } | TimerKind::After { ms } => {
                if ms == 0 {
                    return Err(
                        CogxError::invalid_argument("timer ms must be greater than 0").into(),
                    );
                }
            }
            TimerKind::At { time_ms } => {
                if time_ms <= 0 {
                    return Err(CogxError::invalid_argument("timer time must be positive").into());
                }
            }
        }
        let connection_id = owner.connection_id();
        // 同连接同 id 重放：先移除旧记录，保持配额不重复计数。
        if let Some(seq) = self.id_index.get(&(connection_id, id)).copied() {
            self.remove_record_seq(seq);
        }
        let current_count = self.domain_counts.get(domain).copied().unwrap_or(0);
        if current_count >= MAX_TIMERS_PER_INSTANCE {
            return Err(
                CogxError::new(ErrorCode::TooMany, "timer limit per instance exceeded").into(),
            );
        }
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        let (continuous_deadline_ms, last_continuous_ms, wall_deadline_ms) = match kind {
            TimerKind::Every { ms } | TimerKind::After { ms } => {
                (now_continuous_ms.saturating_add(ms), now_continuous_ms, 0)
            }
            TimerKind::At { time_ms } => (0, now_continuous_ms, time_ms),
        };
        let record = TimerRecord {
            seq,
            id,
            owner,
            domain: domain.to_string(),
            kind,
            continuous_deadline_ms,
            last_continuous_ms,
            wall_deadline_ms,
            registered_wall_ms: now_wall_ms,
        };
        match kind {
            TimerKind::Every { .. } | TimerKind::After { .. } => {
                self.continuous_heap.push(HeapItem {
                    deadline: continuous_deadline_ms,
                    seq,
                });
            }
            TimerKind::At { .. } => {
                let deadline = u64::try_from(wall_deadline_ms).unwrap_or(0);
                self.wall_heap.push(HeapItem { deadline, seq });
            }
        }
        self.records.insert(seq, record);
        self.id_index.insert((connection_id, id), seq);
        self.connection_index
            .entry(connection_id)
            .or_default()
            .push(seq);
        *self.domain_counts.entry(domain.to_string()).or_insert(0) += 1;
        Ok(())
    }

    /// 取消指定连接上的定时器；不存在时返回 `false`（接口层保持幂等成功）。
    pub fn clear(&mut self, connection_id: PageConnectionId, id: u64) -> bool {
        let Some(seq) = self.id_index.remove(&(connection_id, id)) else {
            return false;
        };
        self.remove_record_seq(seq);
        true
    }

    /// 清理指定页面连接绑定的全部定时器，返回清理数量。
    pub fn clear_connection(&mut self, connection_id: PageConnectionId) -> usize {
        let Some(seqs) = self.connection_index.remove(&connection_id) else {
            return 0;
        };
        let mut removed = 0;
        for seq in seqs {
            if let Some(record) = self.records.remove(&seq) {
                self.id_index.remove(&(connection_id, record.id));
                self.decrement_domain(&record.domain);
                removed += 1;
            }
        }
        removed
    }

    /// 清理某个实例域的全部定时器，返回清理数量。
    pub fn clear_instance(&mut self, domain: &str) -> usize {
        let seqs: Vec<u64> = self
            .records
            .values()
            .filter(|record| record.domain == domain)
            .map(|record| record.seq)
            .collect();
        let mut removed = 0;
        for seq in seqs {
            if self.records.contains_key(&seq) {
                self.remove_record_seq(seq);
                removed += 1;
            }
        }
        removed
    }

    /// 计算下一次需要醒来的等待毫秒；上限由调用方（心跳）给定，0 表示有到期项需立即处理。
    pub fn next_wait_ms(
        &mut self,
        now_continuous_ms: u64,
        now_wall_ms: i64,
        max_wait_ms: u64,
    ) -> u64 {
        self.prune_stale_tops();
        let mut wait = max_wait_ms;
        if let Some(top) = self.continuous_heap.peek() {
            if top.deadline <= now_continuous_ms {
                return 0;
            }
            wait = wait.min(top.deadline - now_continuous_ms);
        }
        if let Some(top) = self.wall_heap.peek() {
            let now_wall = u64::try_from(now_wall_ms).unwrap_or(0);
            if top.deadline <= now_wall {
                return 0;
            }
            wait = wait.min(top.deadline - now_wall);
        }
        wait
    }

    /// 收集全部已到期定时器并推进状态：`every` 合并错过的周期，`after`/`at` 触发后移除。
    pub fn collect_due(&mut self, now_continuous_ms: u64, now_wall_ms: i64) -> Vec<TimerFire> {
        let mut fires: Vec<TimerFire> = Vec::new();
        while let Some(top) = self.continuous_heap.peek().copied() {
            if top.deadline > now_continuous_ms {
                break;
            }
            self.continuous_heap.pop();
            let Some(record) = self.records.get(&top.seq).cloned() else {
                continue;
            };
            if record.continuous_deadline_ms != top.deadline {
                continue;
            }
            match record.kind {
                TimerKind::Every { ms } => {
                    // 合并休眠期间跳过的所有周期，只补一次回调。
                    let missed = now_continuous_ms.saturating_sub(top.deadline) / ms;
                    let next_deadline = top
                        .deadline
                        .saturating_add(ms.saturating_mul(missed.saturating_add(1)));
                    let elapsed = now_continuous_ms.saturating_sub(record.last_continuous_ms);
                    if let Some(target) = self.records.get_mut(&top.seq) {
                        target.continuous_deadline_ms = next_deadline;
                        target.last_continuous_ms = now_continuous_ms;
                    }
                    self.continuous_heap.push(HeapItem {
                        deadline: next_deadline,
                        seq: top.seq,
                    });
                    fires.push(TimerFire {
                        id: record.id,
                        owner: record.owner.clone(),
                        domain: record.domain.clone(),
                        now_ms: now_wall_ms,
                        elapsed_ms: elapsed,
                        missed,
                    });
                }
                TimerKind::After { .. } => {
                    let elapsed = now_continuous_ms.saturating_sub(record.last_continuous_ms);
                    self.remove_record_seq(top.seq);
                    fires.push(TimerFire {
                        id: record.id,
                        owner: record.owner.clone(),
                        domain: record.domain.clone(),
                        now_ms: now_wall_ms,
                        elapsed_ms: elapsed,
                        missed: 0,
                    });
                }
                TimerKind::At { .. } => {}
            }
        }
        let now_wall_u64 = u64::try_from(now_wall_ms).unwrap_or(0);
        while let Some(top) = self.wall_heap.peek().copied() {
            if top.deadline > now_wall_u64 {
                break;
            }
            self.wall_heap.pop();
            let Some(record) = self.records.get(&top.seq).cloned() else {
                continue;
            };
            if !matches!(record.kind, TimerKind::At { .. }) {
                continue;
            }
            let elapsed = if now_wall_ms > record.registered_wall_ms {
                (now_wall_ms - record.registered_wall_ms) as u64
            } else {
                0
            };
            self.remove_record_seq(top.seq);
            fires.push(TimerFire {
                id: record.id,
                owner: record.owner.clone(),
                domain: record.domain.clone(),
                now_ms: now_wall_ms,
                elapsed_ms: elapsed,
                missed: 0,
            });
        }
        fires
    }

    /// 当前活跃定时器总数，供测试与调试使用。
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// 指定实例域当前定时器数量。
    pub fn domain_count(&self, domain: &str) -> usize {
        self.domain_counts.get(domain).copied().unwrap_or(0)
    }

    /// 是否没有任何定时器。
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    // 移除单条记录并释放索引与配额；堆中残留条目由取堆顶时惰性跳过。
    fn remove_record_seq(&mut self, seq: u64) -> bool {
        let Some(record) = self.records.remove(&seq) else {
            return false;
        };
        let connection_id = record.owner.connection_id();
        self.id_index.remove(&(connection_id, record.id));
        if let Some(seqs) = self.connection_index.get_mut(&connection_id) {
            seqs.retain(|value| *value != seq);
            if seqs.is_empty() {
                self.connection_index.remove(&connection_id);
            }
        }
        self.decrement_domain(&record.domain);
        true
    }

    // 域计数减一，清零时删键避免长期残留。
    fn decrement_domain(&mut self, domain: &str) {
        if let Some(count) = self.domain_counts.get_mut(domain) {
            if *count > 1 {
                *count -= 1;
            } else {
                self.domain_counts.remove(domain);
            }
        }
    }

    // 跳过堆顶已取消或与当前记录不匹配的条目。
    fn prune_stale_tops(&mut self) {
        while let Some(top) = self.continuous_heap.peek().copied() {
            let active = match self.records.get(&top.seq) {
                Some(record) => {
                    matches!(
                        record.kind,
                        TimerKind::Every { .. } | TimerKind::After { .. }
                    ) && record.continuous_deadline_ms == top.deadline
                }
                None => false,
            };
            if active {
                break;
            }
            self.continuous_heap.pop();
        }
        while let Some(top) = self.wall_heap.peek().copied() {
            let active = match self.records.get(&top.seq) {
                Some(record) => {
                    matches!(record.kind, TimerKind::At { .. })
                        && u64::try_from(record.wall_deadline_ms).unwrap_or(0) == top.deadline
                }
                None => false,
            };
            if active {
                break;
            }
            self.wall_heap.pop();
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
