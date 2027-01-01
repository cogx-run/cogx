//! 插件页面可见性状态跟踪：只做纯计算，不碰网络与计时器。
//!
//! 页面通过 `internal.ready` 与 `internal.page_state` 上报可见性；宿主按最近一次同步时间
//! 判断是否超时。只在可见时累计超时；隐藏期间暂停判定，恢复可见后重新起算。

use std::collections::HashMap;

use crate::contract::PageConnectionId;

/// 单条顶层插件页面连接的状态同步记录。
#[derive(Debug, Clone, PartialEq, Eq)]
struct PageStateEntry {
    /// 页面当前是否可见；隐藏时暂停故障判定。
    visible: bool,
    /// 最近一次状态同步时间（Unix 毫秒）。
    last_report_at: i64,
    /// 当前故障周期是否已上报，避免重复弹窗。
    faulted: bool,
}

/// 插件页面状态跟踪器。
#[derive(Debug, Default)]
pub struct PageStateTracker {
    /// 页面连接编号到可见性/同步时间/故障标记的映射。
    entries: HashMap<PageConnectionId, PageStateEntry>,
    /// 上一次轮询的时间（Unix 毫秒）；用于识别休眠或进程挂起造成的异常轮询间隔。
    last_poll_at: Option<i64>,
}

impl PageStateTracker {
    /// 创建空的页面状态跟踪器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记顶层插件页面连接并写入初始可见性；覆盖旧记录并清除故障标记。
    pub fn register(&mut self, connection: PageConnectionId, visible: bool, now_ms: i64) {
        self.entries.insert(
            connection,
            PageStateEntry {
                visible,
                last_report_at: now_ms,
                faulted: false,
            },
        );
    }

    /// 记录一次页面上报的可见性；刷新最近同步时间并清除故障标记。
    ///
    /// 返回 `Some(visible)` 表示可见性发生了翻转（调用方据此推 `visibility-change` 事件）；
    /// 未知连接或状态未变化返回 `None`。
    pub fn record_state(
        &mut self,
        connection: PageConnectionId,
        visible: bool,
        now_ms: i64,
    ) -> Option<bool> {
        let entry = self.entries.get_mut(&connection)?;
        let changed = entry.visible != visible;
        entry.faulted = false;
        entry.visible = visible;
        entry.last_report_at = now_ms;
        if changed { Some(visible) } else { None }
    }

    /// 读取指定连接最近上报的可见性；未知连接返回 None。
    pub fn reported_visible(&self, connection: PageConnectionId) -> Option<bool> {
        self.entries.get(&connection).map(|entry| entry.visible)
    }

    /// 连接断开时移除对应状态记录。
    pub fn remove(&mut self, connection: PageConnectionId) {
        self.entries.remove(&connection);
    }

    /// 当前登记的顶层连接数量。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 当前是否没有任何登记连接。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 找出超时未同步状态且可见的连接；每条连接每个故障周期只返回一次。
    ///
    /// 轮询间隔大于两倍超时窗口时视为休眠或进程挂起：不把这段时间计入超时，
    /// 把每条记录的同步时间抬到「当前时间 - 半个超时窗口」，恢复后再正常计时。
    pub fn poll_timeouts(&mut self, now_ms: i64, timeout_ms: i64) -> Vec<PageConnectionId> {
        let expected_gap = (timeout_ms / 2).max(1);
        if let Some(previous) = self.last_poll_at {
            let gap = now_ms.saturating_sub(previous);
            if gap > timeout_ms.saturating_mul(2) {
                let baseline = now_ms.saturating_sub(expected_gap);
                for entry in self.entries.values_mut() {
                    entry.last_report_at = entry.last_report_at.max(baseline);
                }
            }
        }
        self.last_poll_at = Some(now_ms);
        let mut result: Vec<PageConnectionId> = Vec::new();
        for (connection, entry) in &mut self.entries {
            if !entry.visible || entry.faulted {
                continue;
            }
            if now_ms - entry.last_report_at < timeout_ms {
                continue;
            }
            entry.faulted = true;
            result.push(*connection);
        }
        result.sort_by_key(|connection| connection.0);
        result
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::PageStateTracker;
    use crate::contract::PageConnectionId;

    // 覆盖：可见连接超过超时时间未同步状态时只上报一次故障。
    #[test]
    fn timeout_reports_fault_once_until_state_sync_or_visibility_cycle() {
        let mut tracker = PageStateTracker::new();
        let connection = PageConnectionId(3);
        tracker.register(connection, true, 0);
        assert!(tracker.poll_timeouts(1499, 1500).is_empty());
        assert_eq!(tracker.poll_timeouts(1500, 1500), vec![connection]);
        // 同一故障周期不重复报
        assert!(tracker.poll_timeouts(9000, 1500).is_empty());

        // 页面恢复同步状态后清除故障标记，重新超时后开启新周期
        assert_eq!(tracker.record_state(connection, true, 9100), None);
        assert!(tracker.poll_timeouts(10_000, 1500).is_empty());
        assert_eq!(tracker.poll_timeouts(10_600, 1500), vec![connection]);

        // 页面隐藏再恢复可见也开启新周期
        assert_eq!(tracker.record_state(connection, false, 11_000), Some(false));
        assert_eq!(tracker.record_state(connection, true, 11_100), Some(true));
        assert!(tracker.poll_timeouts(12_000, 1500).is_empty());
        assert_eq!(tracker.poll_timeouts(12_600, 1500), vec![connection]);
    }

    // 覆盖：状态同步刷新基线；隐藏期间暂停计时，恢复后从当前时间重新起算。
    #[test]
    fn state_sync_refreshes_baseline_and_hidden_pauses_timeout() {
        let mut tracker = PageStateTracker::new();
        let connection = PageConnectionId(1);
        tracker.register(connection, true, 1000);
        assert!(tracker.poll_timeouts(2000, 1500).is_empty());
        assert_eq!(tracker.record_state(connection, true, 2000), None);
        assert!(tracker.poll_timeouts(3000, 1500).is_empty());

        assert_eq!(tracker.record_state(connection, false, 2500), Some(false));
        assert!(tracker.poll_timeouts(10_000, 1500).is_empty());

        assert_eq!(tracker.record_state(connection, true, 11_000), Some(true));
        assert!(tracker.poll_timeouts(12_000, 1500).is_empty());
        assert_eq!(tracker.poll_timeouts(12_500, 1500), vec![connection]);
    }

    // 覆盖：系统休眠或进程挂起导致轮询间隔异常放大时，不把休眠时间计入超时。
    #[test]
    fn long_poll_gap_grants_fresh_timeout_window() {
        let mut tracker = PageStateTracker::new();
        let connection = PageConnectionId(7);
        tracker.register(connection, true, 1000);
        assert!(tracker.poll_timeouts(2000, 1500).is_empty());
        // 休眠 60 秒后恢复：先给一个全新的超时窗口，而不是立刻判故障
        assert!(tracker.poll_timeouts(62_000, 1500).is_empty());
        assert!(tracker.poll_timeouts(62_100, 1500).is_empty());
        assert_eq!(tracker.poll_timeouts(63_000, 1500), vec![connection]);
    }

    // 覆盖：连接断开移除状态；未知连接与重复状态上报不产生事件。
    #[test]
    fn reports_only_known_visibility_transitions() {
        let mut tracker = PageStateTracker::new();
        let connection = PageConnectionId(4);
        assert_eq!(tracker.record_state(connection, false, 100), None);
        assert_eq!(tracker.reported_visible(connection), None);

        tracker.register(connection, true, 0);
        assert_eq!(tracker.reported_visible(connection), Some(true));
        assert_eq!(tracker.record_state(connection, true, 100), None);
        assert_eq!(tracker.record_state(connection, false, 500), Some(false));
        assert_eq!(tracker.reported_visible(connection), Some(false));

        assert_eq!(tracker.len(), 1);
        tracker.remove(connection);
        assert!(tracker.is_empty());
        assert_eq!(tracker.reported_visible(connection), None);
    }
}
