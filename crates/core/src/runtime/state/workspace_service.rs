//! 工作区状态服务：统一持有工作区登记表、已打开运行时、数据统计缓存与批量启动队列。
//!
//! 锁的创建、获取与中毒恢复都收口在这里；业务层通过方法或访问器取得的守卫读写，不直接接触 Mutex / RwLock。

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
use crate::lock_recover;
use crate::read_recover;
use crate::runtime::workspace::WorkspaceRuntime;
use crate::write_recover;

/// 工作区主窗生命周期阶段：记录运行时已加载但主窗尚未完成打开的状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceWindowPhase {
    /// 只加载了运行时，主窗未打开（Solo 或独立坞按需加载）。
    Deferred,
    /// 已请求打开或聚焦主窗，等待窗口层签发主窗令牌。
    Opening,
}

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
    /// 主窗未就绪阶段：Deferred 仅加载运行时，Opening 正在等待窗口层创建或聚焦主窗。
    window_phases: Mutex<HashMap<WorkspaceId, WorkspaceWindowPhase>>,
}

impl WorkspaceService {
    /// 用已加载的工作区登记表创建服务。
    pub fn new(registry: WorkspaceRegistry) -> Self {
        Self {
            registry: Mutex::new(registry),
            runtimes: RwLock::new(HashMap::new()),
            data_cache: RwLock::new(HashMap::new()),
            batch_queues: Mutex::new(HashMap::new()),
            window_phases: Mutex::new(HashMap::new()),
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

    /// 标记工作区仅加载了运行时、主窗尚未打开；已处于 Opening 时不降级。
    pub fn mark_window_deferred(&self, workspace_id: &WorkspaceId) {
        let mut phases = lock_recover(&self.window_phases);
        phases
            .entry(workspace_id.clone())
            .or_insert(WorkspaceWindowPhase::Deferred);
    }

    /// 标记已向窗口层请求打开或聚焦主窗，等待签发主窗令牌。
    pub fn mark_window_opening(&self, workspace_id: &WorkspaceId) {
        let mut phases = lock_recover(&self.window_phases);
        phases.insert(workspace_id.clone(), WorkspaceWindowPhase::Opening);
    }

    /// 清除主窗阶段标记：主窗令牌签发、吊销或运行时卸载时调用。
    pub fn clear_window_phase(&self, workspace_id: &WorkspaceId) {
        let mut phases = lock_recover(&self.window_phases);
        phases.remove(workspace_id);
    }

    /// 读取指定工作区当前的主窗阶段。
    pub fn window_phase(&self, workspace_id: &WorkspaceId) -> Option<WorkspaceWindowPhase> {
        let phases = lock_recover(&self.window_phases);
        phases.get(workspace_id).copied()
    }

    /// 工作区是否处于“运行时已加载但主窗尚未打开”的延迟状态。
    pub fn is_window_deferred(&self, workspace_id: &WorkspaceId) -> bool {
        self.window_phase(workspace_id) == Some(WorkspaceWindowPhase::Deferred)
    }

    /// 工作区是否正在等待窗口层完成主窗打开。
    pub fn is_window_opening(&self, workspace_id: &WorkspaceId) -> bool {
        self.window_phase(workspace_id) == Some(WorkspaceWindowPhase::Opening)
    }
}
