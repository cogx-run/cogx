//! Solo/Weblet 窗口运行态缓存：窗口层独占，供窗口事件落盘与 Core 终止流程读取。

use std::collections::HashMap;
use std::sync::Mutex;

use cogx_core::contract::SoloWindowState;
use cogx_core::identity::SoloWindowRuntime;
use cogx_core::lock_recover;

/// 单个 Solo 窗口缓存条目：运行态登记与最近一次已知状态。
#[derive(Debug, Clone)]
pub(crate) struct CachedSoloWindow {
    /// 窗口运行态登记。
    pub runtime: SoloWindowRuntime,
    /// 最近一次已知的几何与外观状态。
    pub state: SoloWindowState,
    /// 是否有尚未落盘的变更。
    pub dirty: bool,
}

/// 全部 Solo 窗口缓存，按插件域索引。
#[derive(Debug, Default)]
pub(crate) struct SoloWindowCache {
    entries: Mutex<HashMap<String, CachedSoloWindow>>,
}

impl SoloWindowCache {
    /// 新建或覆盖登记条目。
    pub fn insert(&self, runtime: SoloWindowRuntime, state: SoloWindowState) {
        let mut entries = lock_recover(&self.entries);
        entries.insert(
            runtime.domain.clone(),
            CachedSoloWindow {
                runtime,
                state,
                dirty: true,
            },
        );
    }

    /// 按插件域读取副本。
    pub fn get(&self, domain: &str) -> Option<CachedSoloWindow> {
        let entries = lock_recover(&self.entries);
        entries.get(domain).cloned()
    }

    /// 按插件域读取窗口标签。
    pub fn label_for_domain(&self, domain: &str) -> Option<String> {
        let entries = lock_recover(&self.entries);
        entries.get(domain).map(|entry| entry.runtime.label.clone())
    }

    /// 更新窗口状态；dirty 表示需要尽快落盘。
    pub fn update_state(
        &self,
        domain: &str,
        state: SoloWindowState,
        dirty: bool,
    ) -> Option<CachedSoloWindow> {
        let mut entries = lock_recover(&self.entries);
        let entry = entries.get_mut(domain)?;
        entry.state = state;
        if dirty {
            entry.dirty = true;
        }
        Some(entry.clone())
    }

    /// 同步外观标记到缓存，保持落盘内容与窗口实际外观一致。
    pub fn update_appearance(
        &self,
        runtime: &SoloWindowRuntime,
        state: &SoloWindowState,
    ) -> Option<CachedSoloWindow> {
        let mut entries = lock_recover(&self.entries);
        let entry = entries.get_mut(&runtime.domain)?;
        entry.runtime.always_on_top = state.always_on_top;
        entry.runtime.click_through = state.click_through;
        entry.runtime.titlebar = state.titlebar;
        entry.runtime.transparent = state.transparent;
        entry.runtime.visible = runtime.visible;
        entry.state.always_on_top = state.always_on_top;
        entry.state.click_through = state.click_through;
        entry.state.titlebar = state.titlebar;
        entry.state.transparent = state.transparent;
        entry.dirty = true;
        Some(entry.clone())
    }

    /// 同步运行态可见性等标记（不改变几何）。
    pub fn update_runtime(&self, runtime: &SoloWindowRuntime) -> Option<CachedSoloWindow> {
        let mut entries = lock_recover(&self.entries);
        let entry = entries.get_mut(&runtime.domain)?;
        entry.runtime = runtime.clone();
        Some(entry.clone())
    }

    /// 标记已落盘。
    pub fn mark_clean(&self, domain: &str) {
        let mut entries = lock_recover(&self.entries);
        if let Some(entry) = entries.get_mut(domain) {
            entry.dirty = false;
        }
    }

    /// 移除并返回条目。
    pub fn remove(&self, domain: &str) -> Option<CachedSoloWindow> {
        let mut entries = lock_recover(&self.entries);
        entries.remove(domain)
    }

    /// 全部插件域列表（托盘批量操作使用）。
    pub fn domains(&self) -> Vec<String> {
        let entries = lock_recover(&self.entries);
        entries.keys().cloned().collect()
    }
}
