//! 工作区状态服务：统一持有工作区登记表、已打开运行时、数据统计缓存与批量启动队列。
//!
//! 所有锁的获取与中毒恢复都收口在这里，业务层只通过方法读写，不直接触碰底层容器。

use std::collections::HashMap;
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
use crate::runtime::workspace::WorkspaceRuntime;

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
}

impl WorkspaceService {
    /// 用已加载的工作区登记表创建服务。
    pub fn new(registry: WorkspaceRegistry) -> Self {
        Self {
            registry: Mutex::new(registry),
            runtimes: RwLock::new(HashMap::new()),
            data_cache: RwLock::new(HashMap::new()),
            batch_queues: Mutex::new(HashMap::new()),
        }
    }

    /// 获取工作区登记表的锁守卫。
    pub fn registry(&self) -> MutexGuard<'_, WorkspaceRegistry> {
        self.registry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 获取已打开工作区运行时的读守卫。
    pub fn runtimes(&self) -> RwLockReadGuard<'_, HashMap<WorkspaceId, Arc<WorkspaceRuntime>>> {
        self.runtimes
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 获取已打开工作区运行时的写守卫。
    pub fn runtimes_mut(
        &self,
    ) -> RwLockWriteGuard<'_, HashMap<WorkspaceId, Arc<WorkspaceRuntime>>> {
        self.runtimes
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 缓存指定工作区最近一次数据统计结果，供后续查询直接复用。
    pub fn cache_data_report(&self, workspace_id: &WorkspaceId, report: WorkspaceDataView) {
        let mut cache = self
            .data_cache
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache.insert(workspace_id.clone(), report);
    }

    /// 获取工作区批量启动队列的锁守卫。
    pub fn batch_queues(&self) -> MutexGuard<'_, HashMap<WorkspaceId, BatchQueue>> {
        self.batch_queues
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
