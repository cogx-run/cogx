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

    /// 读取启动器快照：合并列表、隐藏项、是否已扫描与最近扫描时间，一次加锁取齐。
    pub fn launcher_snapshot(&self) -> (Vec<LauncherView>, Vec<LauncherView>, bool, Option<i64>) {
        let store = lock_recover(&self.launchers);
        (
            store.list(),
            store.hidden_list(),
            store.has_scanned(),
            store.scanned_at(),
        )
    }

    /// 写入一次平台扫描结果并返回合并后的完整列表。
    pub fn launcher_sync_scanned(&self, scanned: Vec<LauncherView>) -> Vec<LauncherView> {
        lock_recover(&self.launchers).sync_scanned(scanned)
    }

    /// 列出被隐藏的程序启动器。
    pub fn launcher_hidden_list(&self) -> Vec<LauncherView> {
        lock_recover(&self.launchers).hidden_list()
    }

    /// 取消隐藏程序启动器；原本不在隐藏列表返回 false。
    pub fn launcher_unhide(&self, launcher_id: &str) -> anyhow::Result<bool> {
        lock_recover(&self.launchers).unhide(launcher_id)
    }

    /// 是否已完成过至少一次系统扫描。
    pub fn launcher_has_scanned(&self) -> bool {
        lock_recover(&self.launchers).has_scanned()
    }

    /// 最近一次系统扫描时间（Unix 毫秒）；从未扫描为空。
    pub fn launcher_scanned_at(&self) -> Option<i64> {
        lock_recover(&self.launchers).scanned_at()
    }

    /// 清理扫描缓存目录与内存扫描结果，返回释放字节数。
    pub fn launcher_clear_cache(&self) -> u64 {
        lock_recover(&self.launchers).clear_scanned_cache()
    }

    /// 仅清空内存扫描结果（缓存目录已被整体清空时使用）。
    pub fn launcher_reset_scanned(&self) {
        lock_recover(&self.launchers).reset_scanned();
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
