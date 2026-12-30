//! 启动器 Core 方法：所有落盘与状态写入都经 CoreRuntime 单线程执行。

use crate::contract::LauncherView;
use crate::contract::host_api::LauncherUpdateParams;
use crate::lock_recover;

use super::CoreRuntime;

impl CoreRuntime {
    /// 列出启动器：内置项、手动项与已缓存扫描项，不触发系统扫描。
    pub fn launcher_list(&self) -> Vec<LauncherView> {
        lock_recover(&self.launchers).list()
    }

    /// 写入一次平台扫描结果并返回合并后的完整列表。
    pub fn launcher_sync_scanned(&self, scanned: Vec<LauncherView>) -> Vec<LauncherView> {
        lock_recover(&self.launchers).sync_scanned(scanned)
    }

    /// 是否已完成过至少一次系统扫描。
    pub fn launcher_has_scanned(&self) -> bool {
        lock_recover(&self.launchers).has_scanned()
    }

    /// 按标识查找单个启动器；只查内置、手动与已缓存扫描项。
    pub fn launcher_find(&self, launcher_id: &str) -> Option<LauncherView> {
        lock_recover(&self.launchers).find(launcher_id)
    }

    /// 添加手动启动器记录并落盘。
    pub fn launcher_add(&self, record: LauncherView) -> anyhow::Result<LauncherView> {
        lock_recover(&self.launchers).add(record)
    }

    /// 合并更新启动器覆盖配置并落盘。
    pub fn launcher_update(&self, params: &LauncherUpdateParams) -> anyhow::Result<LauncherView> {
        lock_recover(&self.launchers).update(params)
    }

    /// 删除启动器：手动项移除，扫描项隐藏，内置项拒绝。
    pub fn launcher_delete(&self, launcher_id: &str) -> anyhow::Result<bool> {
        lock_recover(&self.launchers).delete(launcher_id)
    }
}
