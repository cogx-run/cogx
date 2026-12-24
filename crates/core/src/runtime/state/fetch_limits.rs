//! 出网 fetch 并发闸门：单实例并发 8、单实例排队 32、全局并发 64。

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use crate::CogxError;
use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;

use super::CoreRuntime;

/// 出网 fetch 并发限制常量：单实例并发 8、单实例排队 32、全局并发 64。
const FETCH_GLOBAL_LIMIT: usize = 64;
const FETCH_PLUGIN_LIMIT: usize = 8;
const FETCH_QUEUE_LIMIT: usize = 32;
/// 出网限流拒绝日志聚合窗口（毫秒）：同一实例同一窗口内只记一条。
const FETCH_RATE_LOG_WINDOW_MS: i64 = 60_000;

// 单个插件的出网并发闸门：信号量控制并发数，等待计数控制排队上限。
struct PluginFetchGate {
    semaphore: Arc<tokio::sync::Semaphore>,
    waiting: Arc<AtomicUsize>,
}

/// 全部插件共享的出网并发闸门集合。
pub struct FetchLimits {
    global: Arc<tokio::sync::Semaphore>,
    plugins: HashMap<(WorkspaceId, PluginId), PluginFetchGate>,
    /// 各实例最近一次写限流拒绝日志的时间（Unix 毫秒），用于 60 秒窗口聚合。
    reject_logged_at: HashMap<(WorkspaceId, PluginId), i64>,
}

impl Default for FetchLimits {
    fn default() -> Self {
        Self {
            global: Arc::new(tokio::sync::Semaphore::new(FETCH_GLOBAL_LIMIT)),
            plugins: HashMap::new(),
            reject_logged_at: HashMap::new(),
        }
    }
}

/// 出网请求许可：持有期间占用一个插件名额与一个全局名额，Drop 时自动释放。
pub struct FetchPermit {
    _plugin: tokio::sync::OwnedSemaphorePermit,
    _global: tokio::sync::OwnedSemaphorePermit,
}

/// 出网闸门快照：由 Core 线程准备，信号量等待在调用方异步完成，避免阻塞 Core 线程。
pub struct FetchGate {
    plugin_semaphore: Arc<tokio::sync::Semaphore>,
    plugin_waiting: Arc<AtomicUsize>,
    global: Arc<tokio::sync::Semaphore>,
}

impl FetchGate {
    /// 占用一个插件名额与一个全局名额；单实例排队超过 32 或全局超过 64 时返回 RATE_LIMITED。
    pub async fn acquire(self) -> anyhow::Result<FetchPermit> {
        let plugin_permit = match Arc::clone(&self.plugin_semaphore).try_acquire_owned() {
            Ok(permit) => permit,
            Err(_) => {
                let guard = FetchWaitingGuard::new(Arc::clone(&self.plugin_waiting));
                if guard.count() > FETCH_QUEUE_LIMIT {
                    return Err(
                        CogxError::new(ErrorCode::RateLimited, "fetch queue is full").into(),
                    );
                }
                Arc::clone(&self.plugin_semaphore)
                    .acquire_owned()
                    .await
                    .map_err(|_| CogxError::internal("fetch limiter closed"))?
            }
        };
        let global_permit = match self.global.try_acquire_owned() {
            Ok(permit) => permit,
            Err(_) => {
                return Err(CogxError::new(
                    ErrorCode::RateLimited,
                    "global fetch concurrency limit reached",
                )
                .into());
            }
        };
        Ok(FetchPermit {
            _plugin: plugin_permit,
            _global: global_permit,
        })
    }
}

// 排队计数守卫：进入等待时加一，拿到许可或取消时减一。
struct FetchWaitingGuard {
    waiting: Arc<AtomicUsize>,
}

impl FetchWaitingGuard {
    fn new(waiting: Arc<AtomicUsize>) -> Self {
        waiting.fetch_add(1, Ordering::SeqCst);
        Self { waiting }
    }

    fn count(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }
}

impl Drop for FetchWaitingGuard {
    fn drop(&mut self) {
        self.waiting.fetch_sub(1, Ordering::SeqCst);
    }
}

impl CoreRuntime {
    /// 准备出网闸门快照：在 Core 线程内取出或创建插件闸门，等待信号量由调用方异步完成。
    pub fn prepare_fetch_gate(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> FetchGate {
        let mut limits = self
            .limits
            .fetch
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let global = Arc::clone(&limits.global);
        let entry = limits
            .plugins
            .entry((workspace_id.clone(), plugin_id.clone()))
            .or_insert_with(|| PluginFetchGate {
                semaphore: Arc::new(tokio::sync::Semaphore::new(FETCH_PLUGIN_LIMIT)),
                waiting: Arc::new(AtomicUsize::new(0)),
            });
        FetchGate {
            plugin_semaphore: Arc::clone(&entry.semaphore),
            plugin_waiting: Arc::clone(&entry.waiting),
            global,
        }
    }

    /// 获取一个出网 fetch 许可：单实例超过 8 个并发时排队，排队超过 32 或全局超过 64 时返回 RATE_LIMITED。
    pub async fn acquire_fetch_permit(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<FetchPermit> {
        self.prepare_fetch_gate(workspace_id, plugin_id)
            .acquire()
            .await
    }

    /// 判断本次 fetch 限流拒绝是否应写日志：同一实例 60 秒窗口内只在首次拒绝时返回 true。
    pub fn claim_fetch_rate_limit_log(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        now_ms: i64,
    ) -> bool {
        let mut limits = self
            .limits
            .fetch
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let key = (workspace_id.clone(), plugin_id.clone());
        if let Some(last) = limits.reject_logged_at.get(&key)
            && now_ms.saturating_sub(*last) < FETCH_RATE_LOG_WINDOW_MS
        {
            return false;
        }
        limits.reject_logged_at.insert(key, now_ms);
        true
    }

    /// 实例结束时移除该插件的出网闸门记录与限流日志窗口，避免长期运行残留。
    pub(super) fn release_fetch_limit(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        let mut limits = self
            .limits
            .fetch
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let key = (workspace_id.clone(), plugin_id.clone());
        limits.plugins.remove(&key);
        limits.reject_logged_at.remove(&key);
    }
}
