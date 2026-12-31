//! 工作区标签页状态：打开、关闭、激活与按资源清理，不持久化、不支持排序。
//!
//! 标签页由 Rust 维护并作为单一真相；文件标签携带渲染处理器标识，插件与预设标签跟随运行实例。

use crate::contract::PluginId;
use crate::contract::PresetId;
use crate::contract::WorkspaceTabKind;
use crate::contract::WorkspaceTabView;
use crate::contract::WorkspaceTabsResult;

/// 工作区标签页状态：按打开顺序保存标签与当前激活项。
#[derive(Debug, Default)]
pub struct WorkspaceTabsState {
    /// 当前标签页列表。
    tabs: Vec<WorkspaceTabView>,
    /// 当前激活的标签页标识。
    active_tab_id: Option<String>,
    /// 是否已完成首次运行态标签同步。
    initialized: bool,
}

impl WorkspaceTabsState {
    /// 导出当前标签页视图。
    pub fn view(&self) -> WorkspaceTabsResult {
        WorkspaceTabsResult {
            items: self.tabs.clone(),
            active_tab_id: self.active_tab_id.clone(),
        }
    }

    /// 是否已完成首次运行态标签同步。
    pub fn initialized(&self) -> bool {
        self.initialized
    }

    /// 标记已完成首次运行态标签同步。
    pub fn mark_initialized(&mut self) {
        self.initialized = true;
    }

    /// 打开或激活指定标签：同标识已存在时复用，否则追加到末尾。
    pub fn open_tab(&mut self, tab: WorkspaceTabView, activate: bool) -> bool {
        let tab_id = tab.tab_id.clone();
        let mut changed = false;
        if let Some(existing) = self.tabs.iter_mut().find(|item| item.tab_id == tab_id) {
            if existing.title != tab.title {
                existing.title = tab.title;
                changed = true;
            }
        } else {
            self.tabs.push(tab);
            changed = true;
        }
        if activate && self.active_tab_id.as_deref() != Some(tab_id.as_str()) {
            self.active_tab_id = Some(tab_id);
            changed = true;
        }
        changed
    }

    /// 首次同步时批量打开初始标签，不改变后续显式打开时的激活规则。
    pub fn open_initial(&mut self, tabs: Vec<WorkspaceTabView>) {
        for tab in tabs {
            let tab_id = tab.tab_id.clone();
            if self.tabs.iter().any(|item| item.tab_id == tab_id) {
                continue;
            }
            self.tabs.push(tab);
            if self.active_tab_id.is_none() {
                self.active_tab_id = Some(tab_id);
            }
        }
    }

    /// 激活指定标签；标签不存在或已激活时返回 false。
    pub fn activate(&mut self, tab_id: &str) -> bool {
        if !self.tabs.iter().any(|item| item.tab_id == tab_id) {
            return false;
        }
        if self.active_tab_id.as_deref() == Some(tab_id) {
            return false;
        }
        self.active_tab_id = Some(tab_id.to_string());
        true
    }

    /// 关闭指定标签并返回被移除的标签；关闭激活标签时优先激活右侧相邻标签。
    pub fn close(&mut self, tab_id: &str) -> Option<WorkspaceTabView> {
        let index = self.tabs.iter().position(|item| item.tab_id == tab_id)?;
        let removed = self.tabs.remove(index);
        if self.active_tab_id.as_deref() == Some(tab_id) {
            let next = self
                .tabs
                .get(index)
                .or_else(|| index.checked_sub(1).and_then(|prev| self.tabs.get(prev)));
            self.active_tab_id = next.map(|item| item.tab_id.clone());
        }
        Some(removed)
    }

    /// 按插件标识移除标签；返回是否移除。
    pub fn remove_plugin(&mut self, plugin_id: &PluginId) -> bool {
        self.remove_matching(|tab| {
            tab.kind == WorkspaceTabKind::Plugin
                && tab.plugin_id.as_deref() == Some(plugin_id.as_str())
        })
    }

    /// 按预设标识移除标签；返回是否移除。
    pub fn remove_preset(&mut self, preset_id: &PresetId) -> bool {
        self.remove_matching(|tab| {
            tab.kind == WorkspaceTabKind::Preset
                && tab.preset_id.as_deref() == Some(preset_id.as_str())
        })
    }

    /// 用保存的快照恢复标签页并标记已初始化；激活项无效时退回第一项。
    pub fn restore(&mut self, tabs: Vec<WorkspaceTabView>, active_tab_id: Option<String>) {
        let active_exists = active_tab_id
            .as_ref()
            .is_some_and(|id| tabs.iter().any(|tab| &tab.tab_id == id));
        self.active_tab_id = if active_exists {
            active_tab_id
        } else {
            tabs.first().map(|tab| tab.tab_id.clone())
        };
        self.tabs = tabs;
        self.initialized = true;
    }

    /// 按给定标识顺序重排标签；未列出的标签保持原顺序追加在末尾。
    pub fn reorder(&mut self, order: &[String]) -> bool {
        let mut next: Vec<WorkspaceTabView> = Vec::with_capacity(self.tabs.len());
        for id in order {
            if let Some(index) = self.tabs.iter().position(|tab| &tab.tab_id == id)
                && !next.iter().any(|tab| &tab.tab_id == id)
            {
                next.push(self.tabs[index].clone());
            }
        }
        for tab in &self.tabs {
            if !next.iter().any(|item| item.tab_id == tab.tab_id) {
                next.push(tab.clone());
            }
        }
        let same = next.len() == self.tabs.len()
            && next
                .iter()
                .zip(self.tabs.iter())
                .all(|(left, right)| left.tab_id == right.tab_id);
        if same {
            return false;
        }
        self.tabs = next;
        true
    }

    /// 直接设置激活项；标签不存在时忽略。
    pub fn set_active(&mut self, tab_id: &str) {
        if self.tabs.iter().any(|tab| tab.tab_id == tab_id) {
            self.active_tab_id = Some(tab_id.to_string());
        }
    }

    /// 关闭全部标签并返回被移除的标签列表。
    pub fn close_all(&mut self) -> Vec<WorkspaceTabView> {
        self.active_tab_id = None;
        std::mem::take(&mut self.tabs)
    }

    // 按条件移除标签并修正激活项；存在多项时只移除第一项。
    fn remove_matching(&mut self, predicate: impl Fn(&WorkspaceTabView) -> bool) -> bool {
        let Some(index) = self.tabs.iter().position(predicate) else {
            return false;
        };
        let removed = self.tabs.remove(index);
        if self.active_tab_id.as_deref() == Some(removed.tab_id.as_str()) {
            let next = self
                .tabs
                .get(index)
                .or_else(|| index.checked_sub(1).and_then(|prev| self.tabs.get(prev)));
            self.active_tab_id = next.map(|item| item.tab_id.clone());
        }
        true
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::WorkspaceTabsState;
    use crate::contract::PresetId;
    use crate::contract::WorkspaceTabKind;
    use crate::contract::WorkspaceTabView;
    use crate::contract::identifiers::PluginId;

    // 构造测试用标签。
    fn tab(tab_id: &str, kind: WorkspaceTabKind) -> WorkspaceTabView {
        WorkspaceTabView {
            tab_id: tab_id.to_string(),
            kind,
            title: tab_id.to_string(),
            path: None,
            plugin_id: None,
            preset_id: None,
            renderer: "builtin.preview".to_string(),
            editable: false,
        }
    }

    // 覆盖：打开去重、激活、关闭激活标签时优先右侧相邻、按插件与预设清理。
    #[test]
    fn opens_activates_closes_and_removes_tabs() -> anyhow::Result<()> {
        let mut state = WorkspaceTabsState::default();
        assert!(state.open_tab(tab("file:a.txt", WorkspaceTabKind::File), true));
        assert_eq!(state.view().active_tab_id.as_deref(), Some("file:a.txt"));
        assert!(state.open_tab(tab("plugin:local.demo", WorkspaceTabKind::Plugin), true));
        assert!(!state.open_tab(tab("plugin:local.demo", WorkspaceTabKind::Plugin), true));
        assert_eq!(
            state.view().active_tab_id.as_deref(),
            Some("plugin:local.demo")
        );
        assert!(!state.activate("plugin:local.demo"));
        assert!(state.activate("file:a.txt"));
        assert_eq!(state.view().active_tab_id.as_deref(), Some("file:a.txt"));
        assert!(!state.activate("missing"));
        let removed = state.close("plugin:local.demo");
        assert!(removed.is_some());
        assert_eq!(state.view().active_tab_id.as_deref(), Some("file:a.txt"));
        let mut plugin_tab = tab("plugin:local.demo", WorkspaceTabKind::Plugin);
        plugin_tab.plugin_id = Some("local.demo".to_string());
        state.open_tab(plugin_tab, true);
        let plugin_id = PluginId::parse("local.demo")?;
        assert!(state.remove_plugin(&plugin_id));
        assert!(!state.remove_plugin(&plugin_id));
        let mut preset_tab = tab("preset:p-00", WorkspaceTabKind::Preset);
        preset_tab.preset_id = Some("p-00".to_string());
        state.open_tab(preset_tab, true);
        let preset_id = PresetId::parse("p-00")?;
        assert!(state.remove_preset(&preset_id));
        Ok(())
    }

    // 覆盖：首次初始标签只补缺失项，并把激活项落在第一个标签上。
    #[test]
    fn initial_tabs_keep_first_active() -> anyhow::Result<()> {
        let mut state = WorkspaceTabsState::default();
        state.open_initial(vec![
            tab("preset:p-00", WorkspaceTabKind::Preset),
            tab("plugin:local.demo", WorkspaceTabKind::Plugin),
        ]);
        assert_eq!(state.view().active_tab_id.as_deref(), Some("preset:p-00"));
        assert_eq!(state.view().items.len(), 2);
        state.open_initial(vec![tab("preset:p-00", WorkspaceTabKind::Preset)]);
        assert_eq!(state.view().items.len(), 2);
        Ok(())
    }

    // 覆盖：快照恢复标记初始化并按保存顺序与激活项还原；无效激活项退回第一项。
    #[test]
    fn restore_normalizes_active_tab_and_marks_initialized() {
        let mut state = WorkspaceTabsState::default();
        let saved = vec![
            tab("plugin:local.b", WorkspaceTabKind::Plugin),
            tab("file:a.txt", WorkspaceTabKind::File),
        ];
        state.restore(saved.clone(), Some("missing".to_string()));
        assert!(state.initialized());
        assert_eq!(state.view().items, saved);
        assert_eq!(
            state.view().active_tab_id.as_deref(),
            Some("plugin:local.b")
        );
        state.restore(saved.clone(), Some("file:a.txt".to_string()));
        assert_eq!(state.view().active_tab_id.as_deref(), Some("file:a.txt"));
    }

    // 覆盖：重排按给定顺序前置、未列出的标签保持原顺序追加，重复与未知标识被忽略。
    #[test]
    fn reorder_moves_listed_tabs_and_keeps_rest() {
        let mut state = WorkspaceTabsState::default();
        state.open_initial(vec![
            tab("file:a.txt", WorkspaceTabKind::File),
            tab("file:b.txt", WorkspaceTabKind::File),
            tab("file:c.txt", WorkspaceTabKind::File),
        ]);
        assert!(!state.reorder(&[
            "file:a.txt".to_string(),
            "file:b.txt".to_string(),
            "file:c.txt".to_string(),
        ]));
        assert!(state.reorder(&[
            "file:c.txt".to_string(),
            "file:missing".to_string(),
            "file:c.txt".to_string(),
        ]));
        let ids: Vec<String> = state
            .view()
            .items
            .into_iter()
            .map(|item| item.tab_id)
            .collect();
        assert_eq!(ids, vec!["file:c.txt", "file:a.txt", "file:b.txt"]);
    }

    // 覆盖：关闭全部标签返回被移除项并清空激活项。
    #[test]
    fn close_all_returns_removed_tabs() {
        let mut state = WorkspaceTabsState::default();
        state.open_initial(vec![
            tab("file:a.txt", WorkspaceTabKind::File),
            tab("file:b.txt", WorkspaceTabKind::File),
        ]);
        let removed = state.close_all();
        assert_eq!(removed.len(), 2);
        assert_eq!(state.view().items.len(), 0);
        assert_eq!(state.view().active_tab_id, None);
        assert!(state.close_all().is_empty());
    }
}
