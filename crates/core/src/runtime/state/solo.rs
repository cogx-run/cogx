//! Solo/Weblet 窗口运行态读写：统一从内存令牌表按插件域访问，不另建平行登记表。

use crate::identity::SoloWindowRuntime;

use super::CoreRuntime;

impl CoreRuntime {
    /// 查询指定插件域的 Solo/Weblet 窗口运行态。
    pub fn solo_window(&self, domain: &str) -> Option<SoloWindowRuntime> {
        let tokens = self
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tokens.lookup_by_domain(domain)?.solo_window().cloned()
    }

    /// 为指定插件域登记 Solo/Weblet 窗口运行态。
    pub fn set_solo_window(&self, domain: &str, runtime: SoloWindowRuntime) -> bool {
        let mut tokens = self
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tokens.set_solo_window(domain, runtime)
    }

    /// 原地更新指定插件域的 Solo/Weblet 窗口运行态。
    pub fn update_solo_window<F, R>(&self, domain: &str, mutate: F) -> Option<R>
    where
        F: FnOnce(&mut SoloWindowRuntime) -> R,
    {
        let mut tokens = self
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tokens.update_solo_window(domain, mutate)
    }

    /// 从令牌条目取出并移除 Solo/Weblet 窗口运行态。
    pub fn take_solo_window(&self, domain: &str) -> Option<SoloWindowRuntime> {
        let mut tokens = self
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tokens.take_solo_window(domain)
    }

    /// 列出全部 Solo/Weblet 窗口运行态。
    pub fn solo_windows(&self) -> Vec<SoloWindowRuntime> {
        let tokens = self
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tokens.solo_windows()
    }
}
