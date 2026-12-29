//! 批量启动队列：按工作区串行，等待上一个插件 `window.cogx` ready 后再启动下一个。

use std::collections::VecDeque;
use std::time::Duration;

use crate::contract::PluginId;
use crate::contract::PresetId;
use crate::contract::WorkspaceId;

use super::CoreRuntime;

/// 插件启动位置：默认按配置，或分屏预设的普通槽 / Solo 槽。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WakePlacement {
    /// 按插件配置与令牌表决定的默认位置。
    Default,
    /// 分屏预设的普通槽（Dock 形态，承载预设当前窗口）。
    PresetPanel { preset_id: PresetId },
    /// 分屏预设的 Solo 槽（独立窗口）。
    PresetSolo { preset_id: PresetId },
}

/// 批量队列里的一项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchItem {
    /// 待启动插件。
    pub plugin_id: PluginId,
    /// 启动位置。
    pub placement: WakePlacement,
}

/// 工作区级批量启动队列。
#[derive(Debug, Default)]
pub struct BatchQueue {
    /// 尚未开始的队列项。
    pub items: VecDeque<BatchItem>,
    /// 正在等待 ready 的当前项。
    pub current: Option<BatchItem>,
    /// 队列代际：每次推进自增，用于让旧的超时任务失效。
    pub generation: u64,
}

impl CoreRuntime {
    /// 把一批插件追加到工作区批量队列，并在空闲时启动第一项。
    pub fn enqueue_batch(&self, workspace_id: &WorkspaceId, items: Vec<BatchItem>) {
        if items.is_empty() {
            return;
        }
        let mut next: Option<BatchItem> = None;
        {
            let mut queues = self.workspace.batch_queues();
            let queue = queues.entry(workspace_id.clone()).or_default();
            for item in items {
                let duplicate =
                    queue.current.as_ref() == Some(&item) || queue.items.contains(&item);
                if duplicate {
                    continue;
                }
                queue.items.push_back(item);
            }
            if queue.current.is_none() {
                queue.generation += 1;
                next = queue.items.pop_front();
                queue.current = next.clone();
            }
        }
        if let Some(item) = next {
            self.run_batch_item(workspace_id, item);
        }
    }

    /// 取消指定分屏预设尚未启动的批量项，并中止它正在等待的当前项。
    ///
    /// 用于关闭预设或切换预设形态，避免旧队列在切换后继续启动插件。
    pub fn cancel_preset_batch(&self, workspace_id: &WorkspaceId, preset_id: &PresetId) {
        let next = {
            let mut queues = self.workspace.batch_queues();
            let Some(queue) = queues.get_mut(workspace_id) else {
                return;
            };
            let belongs = |item: &BatchItem| match &item.placement {
                WakePlacement::PresetPanel { preset_id: owner }
                | WakePlacement::PresetSolo { preset_id: owner } => owner == preset_id,
                WakePlacement::Default => false,
            };
            queue.items.retain(|item| !belongs(item));
            let current_cancelled = queue.current.as_ref().map(belongs).unwrap_or(false);
            if !current_cancelled {
                return;
            }
            queue.current = None;
            queue.generation += 1;
            let next = queue.items.pop_front();
            queue.current = next.clone();
            next
        };
        if let Some(item) = next {
            self.run_batch_item(workspace_id, item);
        }
    }

    /// 插件 ready 后推进批量队列；只有匹配当前项才推进。
    pub fn notify_plugin_ready_for_batch(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        let next = {
            let mut queues = self.workspace.batch_queues();
            let Some(queue) = queues.get_mut(workspace_id) else {
                return;
            };
            let matched = queue
                .current
                .as_ref()
                .map(|item| &item.plugin_id == plugin_id)
                .unwrap_or(false);
            if !matched {
                return;
            }
            queue.generation += 1;
            let next = queue.items.pop_front();
            queue.current = next.clone();
            next
        };
        if let Some(item) = next {
            self.run_batch_item(workspace_id, item);
        }
    }

    // 启动当前队列项；已运行或无法启动时立即推进下一项，新启动的等待 ready 或超时。
    fn run_batch_item(&self, workspace_id: &WorkspaceId, item: BatchItem) {
        let started = self.start_batch_wake(workspace_id, &item);
        if started {
            self.arm_batch_timeout(workspace_id, item);
            return;
        }
        self.advance_batch(workspace_id, &item);
    }

    // 等待 ready 超时后推进下一项；用代际编号防止旧定时器干扰新队列。
    fn arm_batch_timeout(&self, workspace_id: &WorkspaceId, item: BatchItem) {
        let timeout_secs = self.ready_timeout_secs.max(1);
        let generation = {
            let queues = self.workspace.batch_queues();
            queues
                .get(workspace_id)
                .map(|queue| queue.generation)
                .unwrap_or(0)
        };
        let workspace = workspace_id.clone();
        self.schedule_after(Duration::from_secs(timeout_secs), move |core| {
            let matched = {
                let mut queues = core.workspace.batch_queues();
                let matched = match queues.get(&workspace) {
                    Some(queue) => {
                        queue.generation == generation && queue.current.as_ref() == Some(&item)
                    }
                    None => false,
                };
                if matched && let Some(queue) = queues.get_mut(&workspace) {
                    queue.current = None;
                }
                matched
            };
            if matched {
                core.advance_batch_after_reset(&workspace);
            }
        });
    }

    // 超时清空当前项后启动队列里的下一项。
    fn advance_batch_after_reset(&self, workspace_id: &WorkspaceId) {
        let next = {
            let mut queues = self.workspace.batch_queues();
            let Some(queue) = queues.get_mut(workspace_id) else {
                return;
            };
            queue.generation += 1;
            let next = queue.items.pop_front();
            queue.current = next.clone();
            next
        };
        if let Some(item) = next {
            self.run_batch_item(workspace_id, item);
        }
    }

    // 当前项未进入等待（已运行/失败）时立即推进下一项。
    fn advance_batch(&self, workspace_id: &WorkspaceId, finished: &BatchItem) {
        let next = {
            let mut queues = self.workspace.batch_queues();
            let Some(queue) = queues.get_mut(workspace_id) else {
                return;
            };
            if queue.current.as_ref() != Some(finished) {
                return;
            }
            queue.generation += 1;
            let next = queue.items.pop_front();
            queue.current = next.clone();
            next
        };
        if let Some(item) = next {
            self.run_batch_item(workspace_id, item);
        }
    }
}
