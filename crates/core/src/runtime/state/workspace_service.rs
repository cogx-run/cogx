//! 工作区状态服务：统一持有工作区登记表、已打开运行时、数据统计缓存与批量启动队列。
//!
//! 锁的创建、获取与中毒恢复都收口在这里；业务层通过方法或访问器取得的守卫读写，不直接接触 Mutex / RwLock。

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::RwLock;
use std::sync::RwLockReadGuard;
use std::sync::RwLockWriteGuard;

use crate::WorkspaceRegistry;
use crate::contract::WorkspaceDataView;
use crate::contract::WorkspaceId;

use super::BatchQueue;
use crate::lock_recover;
use crate::read_recover;
use crate::runtime::workspace::WorkspaceRuntime;
use crate::write_recover;

/// 工作区状态服务：登记信息、运行时实例与缓存按工作区短 ID 索引。
pub struct WorkspaceService {
    /// 全局工作区登记表的内存镜像。
    registry: Mutex<WorkspaceRegistry>,
    /// 已打开工作区的运行时；键为工作区短 ID。
    runtimes: RwLock<HashMap<WorkspaceId, Arc<WorkspaceRuntime>>>,
    /// 数据管理磁盘统计缓存；按工作区保存最近一次异步统计结果。
    data_cache: RwLock<HashMap<WorkspaceId, WorkspaceDataView>>,
    /// 工作区级批量启动队列。
    batch_queues: Mutex<HashMap<WorkspaceId, BatchQueue>>,
    /// 仅加载了运行时、主窗尚未打开的工作区集合。
    deferred_windows: Mutex<HashSet<WorkspaceId>>,
}

impl WorkspaceService {
    /// 用已加载的工作区登记表创建服务。
    pub fn new(registry: WorkspaceRegistry) -> Self {
        Self {
            registry: Mutex::new(registry),
            runtimes: RwLock::new(HashMap::new()),
            data_cache: RwLock::new(HashMap::new()),
            batch_queues: Mutex::new(HashMap::new()),
            deferred_windows: Mutex::new(HashSet::new()),
        }
    }

    /// 获取工作区登记表的锁守卫。
    pub fn registry(&self) -> MutexGuard<'_, WorkspaceRegistry> {
        lock_recover(&self.registry)
    }

    /// 获取已打开工作区运行时的读守卫。
    pub fn runtimes(&self) -> RwLockReadGuard<'_, HashMap<WorkspaceId, Arc<WorkspaceRuntime>>> {
        read_recover(&self.runtimes)
    }

    /// 获取已打开工作区运行时的写守卫。
    pub fn runtimes_mut(
        &self,
    ) -> RwLockWriteGuard<'_, HashMap<WorkspaceId, Arc<WorkspaceRuntime>>> {
        write_recover(&self.runtimes)
    }

    /// 缓存指定工作区最近一次数据统计结果，供后续查询直接复用。
    pub fn cache_data_report(&self, workspace_id: &WorkspaceId, report: WorkspaceDataView) {
        let mut cache = write_recover(&self.data_cache);
        cache.insert(workspace_id.clone(), report);
    }

    /// 获取工作区批量启动队列的锁守卫。
    pub fn batch_queues(&self) -> MutexGuard<'_, HashMap<WorkspaceId, BatchQueue>> {
        lock_recover(&self.batch_queues)
    }

    /// 标记工作区仅加载了运行时、主窗尚未打开。
    pub fn mark_window_deferred(&self, workspace_id: &WorkspaceId) {
        let mut deferred = lock_recover(&self.deferred_windows);
        deferred.insert(workspace_id.clone());
    }

    /// 清除工作区主窗延迟标记。
    pub fn clear_window_deferred(&self, workspace_id: &WorkspaceId) {
        let mut deferred = lock_recover(&self.deferred_windows);
        deferred.remove(workspace_id);
    }

    /// 工作区是否处于“运行时已加载但主窗尚未打开”的延迟状态。
    pub fn is_window_deferred(&self, workspace_id: &WorkspaceId) -> bool {
        let deferred = lock_recover(&self.deferred_windows);
        deferred.contains(workspace_id)
    }
}
