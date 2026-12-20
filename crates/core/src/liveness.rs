use std::collections::HashMap;

use crate::contract::PageConnectionId;

/// 页面上报的状态快照：由页面主动同步给宿主，用于状态展示与故障判断。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportedPageState {
    /// 页面当前是否可见。
    pub visible: bool,
    /// 页面当前是否获得焦点。
    pub focused: bool,
    /// 文档 readyState 文本（如 `complete`）。
    pub ready_state: String,
    /// 是否为顶层文档。
    pub top: bool,
}

/// 单条顶层插件页面连接的状态同步记录。
#[derive(Debug, Clone, PartialEq, Eq)]
struct PageStateEntry {
    /// 页面当前是否可见；隐藏/冻结时暂停故障判定。
    visible: bool,
    /// 页面当前是否获得焦点。
    focused: bool,
    /// 文档 readyState 文本。
    ready_state: String,
    /// 是否为顶层文档。
    top: bool,
    /// 最近一次状态同步时间（Unix 毫秒）。
    last_report_at: i64,
    /// 当前故障周期是否已上报，避免重复弹窗。
    faulted: bool,
}

/// 插件页面状态跟踪器：只做纯计算，不碰网络与计时器。
///
/// 页面通过 `internal.ready` 与 `internal.page_state` 主动同步状态；宿主按最近一次同步时间
/// 判断是否超时。只在可见时累计超时；隐藏期间暂停判定，恢复可见后重新起算。
#[derive(Debug, Default)]
pub struct PageStateTracker {
    entries: HashMap<PageConnectionId, PageStateEntry>,
}

impl PageStateTracker {
    /// 创建空的页面状态跟踪器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记顶层插件页面连接并写入初始状态；覆盖旧记录并清除故障标记。
    pub fn register(
        &mut self,
        connection: PageConnectionId,
        state: ReportedPageState,
        now_ms: i64,
    ) {
        self.entries.insert(
            connection,
            PageStateEntry {
                visible: state.visible,
                focused: state.focused,
                ready_state: state.ready_state,
                top: state.top,
                last_report_at: now_ms,
                faulted: false,
            },
        );
    }

    /// 记录一次页面上报的状态；未知连接返回 false。
    ///
    /// 任意状态同步都刷新最近同步时间；从隐藏恢复为可见时清除故障标记，重新开始一轮判定。
    pub fn record_state(
        &mut self,
        connection: PageConnectionId,
        state: ReportedPageState,
        now_ms: i64,
    ) -> bool {
        let Some(entry) = self.entries.get_mut(&connection) else {
            return false;
        };
        // 任意一次状态同步都证明页面仍在工作，清除当前故障周期并重新起算。
        entry.faulted = false;
        entry.visible = state.visible;
        entry.focused = state.focused;
        entry.ready_state = state.ready_state;
        entry.top = state.top;
        entry.last_report_at = now_ms;
        true
    }

    /// 读取指定连接最近上报的页面状态快照。
    pub fn reported_state(&self, connection: PageConnectionId) -> Option<ReportedPageState> {
        let entry = self.entries.get(&connection)?;
        Some(ReportedPageState {
            visible: entry.visible,
            focused: entry.focused,
            ready_state: entry.ready_state.clone(),
            top: entry.top,
        })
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
    pub fn poll_timeouts(&mut self, now_ms: i64, timeout_ms: i64) -> Vec<PageConnectionId> {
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
    use super::ReportedPageState;
    use crate::contract::PageConnectionId;

    // 构造默认可见、顶层、已完成的状态快照。
    fn visible_state() -> ReportedPageState {
        ReportedPageState {
            visible: true,
            focused: true,
            ready_state: "complete".to_string(),
            top: true,
        }
    }

    // 覆盖：可见连接超过超时时间未同步状态时只上报一次故障。
    #[test]
    fn timeout_reports_fault_once_until_state_sync_or_visibility_cycle() {
        let mut tracker = PageStateTracker::new();
        let connection = PageConnectionId(3);
        tracker.register(connection, visible_state(), 0);
        assert!(tracker.poll_timeouts(1499, 1500).is_empty());
        assert_eq!(tracker.poll_timeouts(1500, 1500), vec![connection]);
        // 同一故障周期不重复报
        assert!(tracker.poll_timeouts(9000, 1500).is_empty());

        // 页面恢复同步状态后清除故障标记，重新超时后开启新周期
        assert!(tracker.record_state(connection, visible_state(), 9100));
        assert!(tracker.poll_timeouts(10_000, 1500).is_empty());
        assert_eq!(tracker.poll_timeouts(10_600, 1500), vec![connection]);

        // 页面隐藏再恢复可见也开启新周期
        let mut hidden = visible_state();
        hidden.visible = false;
        assert!(tracker.record_state(connection, hidden, 11_000));
        let mut visible = visible_state();
        visible.focused = false;
        assert!(tracker.record_state(connection, visible, 11_100));
        assert!(tracker.poll_timeouts(12_000, 1500).is_empty());
        assert_eq!(tracker.poll_timeouts(12_600, 1500), vec![connection]);
    }

    // 覆盖：状态同步会刷新最近同步时间；隐藏期间暂停计时，恢复后从当前时间重新起算。
    #[test]
    fn state_sync_refreshes_baseline_and_hidden_pauses_timeout() {
        let mut tracker = PageStateTracker::new();
        let connection = PageConnectionId(1);
        tracker.register(connection, visible_state(), 1000);
        assert!(tracker.poll_timeouts(2000, 1500).is_empty());
        assert!(tracker.record_state(connection, visible_state(), 2000));
        assert!(tracker.poll_timeouts(3000, 1500).is_empty());

        let mut hidden = visible_state();
        hidden.visible = false;
        assert!(tracker.record_state(connection, hidden, 2500));
        assert!(tracker.poll_timeouts(10_000, 1500).is_empty());

        assert!(tracker.record_state(connection, visible_state(), 11_000));
        assert!(tracker.poll_timeouts(12_000, 1500).is_empty());
        assert_eq!(tracker.poll_timeouts(12_500, 1500), vec![connection]);
    }

    // 覆盖：连接断开移除后状态表彻底清空该连接。
    #[test]
    fn remove_cleans_connection_state() {
        let mut tracker = PageStateTracker::new();
        let connection = PageConnectionId(1);
        tracker.register(connection, visible_state(), 0);
        assert_eq!(tracker.len(), 1);
        tracker.remove(connection);
        assert!(tracker.is_empty());
        assert_eq!(tracker.reported_state(connection), None);
    }

    // 覆盖：上报状态更新焦点、readyState 与顶层标记，未知连接忽略。
    #[test]
    fn updates_and_reads_reported_page_state() {
        let mut tracker = PageStateTracker::new();
        let connection = PageConnectionId(4);
        assert!(!tracker.record_state(connection, visible_state(), 100));
        assert_eq!(tracker.reported_state(connection), None);

        tracker.register(connection, visible_state(), 0);
        assert_eq!(tracker.reported_state(connection), Some(visible_state()));

        let updated = ReportedPageState {
            visible: false,
            focused: true,
            ready_state: "interactive".to_string(),
            top: false,
        };
        assert!(tracker.record_state(connection, updated.clone(), 500));
        assert_eq!(tracker.reported_state(connection), Some(updated));
    }
}
