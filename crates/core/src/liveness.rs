use std::collections::HashMap;

use crate::contract::PageConnectionId;

/// 页面上报的状态快照：随心跳顺便带上，供诊断与故障判断参考。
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

/// 单条顶层插件页面连接的心跳状态。
#[derive(Debug, Clone, PartialEq, Eq)]
struct HeartbeatEntry {
    /// 页面当前是否可见；隐藏/冻结时暂停计时与故障判定。
    visible: bool,
    /// 页面当前是否获得焦点。
    focused: bool,
    /// 文档 readyState 文本。
    ready_state: String,
    /// 是否为顶层文档。
    top: bool,
    /// 最近一次成功 pong 或重置基线的时间（Unix 毫秒）。
    last_pong_at: i64,
    /// 下一次下发的 ping 序号，用于忽略过期 pong。
    next_seq: u64,
    /// 当前在途 ping 的 `(序号, 发送时间)`；没有在途时为 None。
    awaiting: Option<(u64, i64)>,
    /// 当前故障周期是否已上报，避免重复弹窗。
    faulted: bool,
}

/// 插件心跳状态机：只做纯计算，不碰网络与计时器。
///
/// 只在可见时累计失败；隐藏/冻结期间清空未回 ping 并重置基线，恢复可见后重新开始。
#[derive(Debug, Default)]
pub struct HeartbeatTracker {
    entries: HashMap<PageConnectionId, HeartbeatEntry>,
}

impl HeartbeatTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记顶层插件页面连接；覆盖旧记录并重置序号与在途状态。
    pub fn register(&mut self, connection: PageConnectionId, visible: bool, now_ms: i64) {
        self.entries.insert(
            connection,
            HeartbeatEntry {
                visible,
                focused: false,
                ready_state: "complete".to_string(),
                top: true,
                last_pong_at: now_ms,
                next_seq: 0,
                awaiting: None,
                faulted: false,
            },
        );
    }

    /// 更新页面上报的焦点、readyState 与顶层标记；可见性变化时同步重置心跳基线。
    pub fn update_reported_state(
        &mut self,
        connection: PageConnectionId,
        visible: bool,
        focused: bool,
        ready_state: String,
        top: bool,
        now_ms: i64,
    ) {
        let Some(entry) = self.entries.get_mut(&connection) else {
            return;
        };
        if entry.visible != visible {
            entry.awaiting = None;
            entry.last_pong_at = now_ms;
            if visible {
                entry.faulted = false;
            }
        }
        entry.visible = visible;
        entry.focused = focused;
        entry.ready_state = ready_state;
        entry.top = top;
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

    /// 连接断开时移除对应心跳状态。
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

    /// 页面可见性变化：切换时重置基线并清掉未回 ping，避免隐藏冻结被误判。
    pub fn set_visible(&mut self, connection: PageConnectionId, visible: bool, now_ms: i64) {
        let Some(entry) = self.entries.get_mut(&connection) else {
            return;
        };
        if entry.visible == visible {
            return;
        }
        entry.visible = visible;
        entry.awaiting = None;
        entry.last_pong_at = now_ms;
        if visible {
            entry.faulted = false;
        }
    }

    /// 收到 pong：只接受当前在途序号，更新基线并清除故障标记。
    pub fn record_pong(
        &mut self,
        connection: PageConnectionId,
        seq: u64,
        visible: bool,
        now_ms: i64,
    ) -> bool {
        let Some(entry) = self.entries.get_mut(&connection) else {
            return false;
        };
        let Some((expected_seq, _)) = entry.awaiting else {
            return false;
        };
        if expected_seq != seq {
            return false;
        }
        entry.awaiting = None;
        entry.last_pong_at = now_ms;
        entry.faulted = false;
        entry.visible = visible;
        true
    }

    /// 找出该发 ping 的连接，并登记为在途；隐藏或已有在途或已故障的连接跳过。
    pub fn due_pings(&mut self, now_ms: i64, interval_ms: i64) -> Vec<(PageConnectionId, u64)> {
        let mut result: Vec<(PageConnectionId, u64)> = Vec::new();
        for (connection, entry) in &mut self.entries {
            if !entry.visible || entry.faulted || entry.awaiting.is_some() {
                continue;
            }
            if now_ms - entry.last_pong_at < interval_ms {
                continue;
            }
            entry.next_seq += 1;
            let seq = entry.next_seq;
            entry.awaiting = Some((seq, now_ms));
            result.push((*connection, seq));
        }
        result.sort_by_key(|(connection, _)| connection.0);
        result
    }

    /// 找出超时未回 pong 的连接；每条连接每个故障周期只返回一次。
    pub fn poll_timeouts(&mut self, now_ms: i64, timeout_ms: i64) -> Vec<PageConnectionId> {
        let mut result: Vec<PageConnectionId> = Vec::new();
        for (connection, entry) in &mut self.entries {
            if !entry.visible || entry.faulted {
                continue;
            }
            let Some((_, sent_at)) = entry.awaiting else {
                continue;
            };
            if now_ms - sent_at < timeout_ms {
                continue;
            }
            entry.awaiting = None;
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
    use super::HeartbeatTracker;
    use super::ReportedPageState;
    use crate::contract::PageConnectionId;

    // 覆盖：只给可见连接按间隔发 ping，已有在途时不重复发。
    #[test]
    fn sends_ping_only_to_visible_and_respects_interval() {
        let mut tracker = HeartbeatTracker::new();
        let visible = PageConnectionId(1);
        let hidden = PageConnectionId(2);
        tracker.register(visible, true, 0);
        tracker.register(hidden, false, 0);

        assert!(tracker.due_pings(999, 1000).is_empty());
        let pings = tracker.due_pings(1000, 1000);
        assert_eq!(pings, vec![(visible, 1)]);
        // 已有在途，不重复发
        assert!(tracker.due_pings(2000, 1000).is_empty());
    }

    // 覆盖：pong 清空在途状态；隐藏期间不计超时，恢复后重新起算。
    #[test]
    fn pong_clears_awaiting_and_hidden_pauses_timeout() {
        let mut tracker = HeartbeatTracker::new();
        let connection = PageConnectionId(1);
        tracker.register(connection, true, 0);
        let pings = tracker.due_pings(1000, 1000);
        assert_eq!(pings, vec![(connection, 1)]);
        assert!(tracker.record_pong(connection, 1, true, 1100));
        assert!(tracker.poll_timeouts(5000, 1500).is_empty());

        let pings = tracker.due_pings(2100, 1000);
        assert_eq!(pings, vec![(connection, 2)]);
        // 页面隐藏后不计故障，恢复可见重置基线
        tracker.set_visible(connection, false, 2200);
        assert!(tracker.poll_timeouts(10_000, 1500).is_empty());
        tracker.set_visible(connection, true, 11_000);
        assert!(tracker.due_pings(11_500, 1000).is_empty());
        assert_eq!(tracker.due_pings(12_000, 1000), vec![(connection, 3)]);
    }

    // 覆盖：超时只上报一次故障；错序号 pong 不接受，隐藏再恢复开启新周期。
    #[test]
    fn timeout_reports_fault_once_until_pong_or_visibility_cycle() {
        let mut tracker = HeartbeatTracker::new();
        let connection = PageConnectionId(3);
        tracker.register(connection, true, 0);
        assert_eq!(tracker.due_pings(1000, 1000), vec![(connection, 1)]);
        assert!(tracker.poll_timeouts(2499, 1500).is_empty());
        assert_eq!(tracker.poll_timeouts(2500, 1500), vec![connection]);
        // 同一故障周期不重复报
        assert!(tracker.poll_timeouts(9000, 1500).is_empty());
        assert!(tracker.due_pings(9000, 1000).is_empty());

        // 错序号 pong 不接受
        assert!(!tracker.record_pong(connection, 99, true, 9100));
        // 隐藏再恢复开启新周期
        tracker.set_visible(connection, false, 9200);
        tracker.set_visible(connection, true, 9300);
        assert_eq!(tracker.due_pings(10_300, 1000), vec![(connection, 2)]);
    }

    // 覆盖：连接断开移除后心跳表彻底清空该连接。
    #[test]
    fn remove_cleans_connection_state() {
        let mut tracker = HeartbeatTracker::new();
        let connection = PageConnectionId(1);
        tracker.register(connection, true, 0);
        assert_eq!(tracker.len(), 1);
        tracker.remove(connection);
        assert!(tracker.is_empty());
    }

    // 覆盖：上报状态更新焦点、readyState 与顶层标记，未知连接忽略且查询为 None。
    #[test]
    fn updates_and_reads_reported_page_state() {
        let mut tracker = HeartbeatTracker::new();
        let connection = PageConnectionId(4);
        assert_eq!(tracker.reported_state(connection), None);
        tracker.update_reported_state(connection, true, true, "complete".to_string(), true, 100);
        assert_eq!(tracker.reported_state(connection), None);

        tracker.register(connection, true, 0);
        assert_eq!(
            tracker.reported_state(connection),
            Some(ReportedPageState {
                visible: true,
                focused: false,
                ready_state: "complete".to_string(),
                top: true,
            })
        );

        tracker.update_reported_state(
            connection,
            false,
            true,
            "interactive".to_string(),
            false,
            500,
        );
        assert_eq!(
            tracker.reported_state(connection),
            Some(ReportedPageState {
                visible: false,
                focused: true,
                ready_state: "interactive".to_string(),
                top: false,
            })
        );
    }

    // 覆盖：上报可见性变化时清空在途 ping 并重置心跳基线。
    #[test]
    fn reported_visibility_change_resets_heartbeat_baseline() {
        let mut tracker = HeartbeatTracker::new();
        let connection = PageConnectionId(5);
        tracker.register(connection, true, 0);
        assert_eq!(tracker.due_pings(1000, 1000), vec![(connection, 1)]);

        // 隐藏后清空在途，长时间不回复也不记故障
        tracker.update_reported_state(connection, false, false, "hidden".to_string(), true, 1500);
        assert!(tracker.poll_timeouts(10_000, 1500).is_empty());

        // 恢复可见重置基线，需再经过一个间隔才发下一次 ping
        tracker.update_reported_state(connection, true, true, "complete".to_string(), true, 11_000);
        assert!(tracker.due_pings(11_500, 1000).is_empty());
        assert_eq!(tracker.due_pings(12_000, 1000), vec![(connection, 2)]);
    }
}
