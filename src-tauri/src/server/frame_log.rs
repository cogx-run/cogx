//! 非法帧日志限频：同一事件在 60 秒窗口内只记首条，窗口切换后的下一条附带被抑制条数。
//!
//! 限频状态挂在 `ServerState` 上，每个服务实例独立维护，测试与多实例互不影响。

use std::collections::HashMap;

/// 日志聚合窗口长度（毫秒）。
const WINDOW_MS: i64 = 60_000;

/// 单个事件的日志窗口状态。
#[derive(Default)]
struct FrameLogWindow {
    /// 当前窗口起始时间（Unix 毫秒）。
    window_start_ms: i64,
    /// 当前窗口内被抑制的条数。
    suppressed: u64,
    /// 当前窗口是否已经落过首条日志。
    logged: bool,
}

/// 按事件名维护窗口的非法帧限频器。
#[derive(Default)]
pub(crate) struct InvalidFrameLimiter {
    /// 事件名到窗口状态的映射。
    windows: HashMap<String, FrameLogWindow>,
}

impl InvalidFrameLimiter {
    /// 创建空的限频器，由服务启动时装配到 `ServerState`。
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// 记录一次非法帧；返回需要写日志的文本，None 表示窗口内被抑制。
    pub(crate) fn record(&mut self, event: &str, message: &str, now_ms: i64) -> Option<String> {
        let window = self.windows.entry(event.to_string()).or_default();
        if window.logged && now_ms.saturating_sub(window.window_start_ms) < WINDOW_MS {
            window.suppressed = window.suppressed.saturating_add(1);
            return None;
        }
        let suppressed = window.suppressed;
        window.window_start_ms = now_ms;
        window.suppressed = 0;
        window.logged = true;
        if suppressed > 0 {
            Some(format!("{message}; suppressed={suppressed}"))
        } else {
            Some(message.to_string())
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::InvalidFrameLimiter;

    // 覆盖：同一事件窗口内只记首条，窗口切换后附带被抑制条数；不同事件互不影响。
    #[test]
    fn aggregates_invalid_frame_logs_within_window() {
        let mut limiter = InvalidFrameLimiter::new();
        assert_eq!(
            limiter.record("ws.frame", "text frame ignored", 1_000),
            Some("text frame ignored".to_string())
        );
        assert_eq!(
            limiter.record("ws.frame", "text frame ignored", 30_000),
            None
        );
        assert_eq!(
            limiter.record("ws.frame", "text frame ignored", 60_999),
            None
        );
        assert_eq!(
            limiter.record("ws.frame", "text frame ignored", 61_000),
            Some("text frame ignored; suppressed=2".to_string())
        );
        assert_eq!(
            limiter.record("ipc.frame", "invalid frame", 1_000),
            Some("invalid frame".to_string())
        );
    }
}
