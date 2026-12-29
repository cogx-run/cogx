//! 令牌表的只读查询：按连接、工作区、宿主能力与窗口运行态取快照。

use crate::contract::PageConnectionId;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;

use super::super::HostCapability;
use super::super::SoloWindowRuntime;
use super::super::Token;
use super::super::TokenIdentity;
use super::TokenTable;

impl TokenTable {
    /// 按页面连接查所属插件条目。
    pub fn lookup_by_connection(&self, connection_id: PageConnectionId) -> Option<TokenIdentity> {
        for entry in self.entries.values() {
            if entry.page_connections().contains(&connection_id) {
                return Some(entry.clone());
            }
        }
        None
    }

    /// 返回某工作区运行中的插件标识（按字典序）。
    pub fn running_plugin_ids(&self, workspace_id: &WorkspaceId) -> Vec<PluginId> {
        let mut ids: Vec<PluginId> = Vec::new();
        for entry in self.entries.values() {
            if entry.is_plugin()
                && entry.workspace_id() == Some(workspace_id)
                && let Some(plugin_id) = entry.plugin_id()
            {
                ids.push(plugin_id);
            }
        }
        ids.sort();
        ids
    }

    /// 返回全部以壁纸模式运行的插件条目快照（按域名排序）。
    pub fn wallpaper_instances(&self) -> Vec<TokenIdentity> {
        let mut items: Vec<TokenIdentity> = Vec::new();
        for entry in self.entries.values() {
            if entry.is_plugin()
                && entry.plugin_mode() == Some(crate::contract::PluginMode::Wallpaper)
            {
                items.push(entry.clone());
            }
        }
        items.sort_by_key(|entry| entry.domain().unwrap_or_default());
        items
    }

    /// 按显示器标识查找正在运行的插件壁纸令牌与条目快照。
    pub fn find_wallpaper_by_display(&self, display_id: &str) -> Option<(Token, TokenIdentity)> {
        for (token, entry) in &self.entries {
            if entry.is_plugin()
                && entry.plugin_mode() == Some(crate::contract::PluginMode::Wallpaper)
                && entry.display_id() == Some(display_id)
            {
                return Some((token.clone(), entry.clone()));
            }
        }
        None
    }

    /// 查找占用指定显示器的分屏预设壁纸能力条目。
    pub fn find_preset_wallpaper_by_display(
        &self,
        display_id: &str,
    ) -> Option<(Token, TokenIdentity)> {
        for (token, entry) in &self.entries {
            if entry.is_capability()
                && entry.window_kind() == super::super::WindowKind::Presets
                && entry.display_id() == Some(display_id)
            {
                return Some((token.clone(), entry.clone()));
            }
        }
        None
    }

    /// 查找指定预设当前持有的壁纸能力条目。
    pub fn find_preset_wallpaper(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &crate::contract::PresetId,
    ) -> Option<(Token, TokenIdentity)> {
        let capability = HostCapability::Preset(preset_id.clone());
        for (token, entry) in &self.entries {
            if entry.workspace_id() == Some(workspace_id)
                && entry.capability() == Some(&capability)
                && entry.display_id().is_some()
            {
                return Some((token.clone(), entry.clone()));
            }
        }
        None
    }

    /// 返回全部插件条目快照（按域名排序，便于稳定输出）。
    pub fn plugin_instances(&self) -> Vec<TokenIdentity> {
        let mut items: Vec<TokenIdentity> = Vec::new();
        for entry in self.entries.values() {
            if entry.is_plugin() {
                items.push(entry.clone());
            }
        }
        items.sort_by_key(|entry| entry.domain().unwrap_or_default());
        items
    }

    /// 返回全部条目快照（按窗口标签/域名排序），供窗口存活判断与测试使用。
    pub fn all_entries(&self) -> Vec<TokenIdentity> {
        let mut items: Vec<TokenIdentity> = self.entries.values().cloned().collect();
        items.sort_by_key(|entry| entry.domain().unwrap_or_default());
        items
    }

    /// 按工作区与宿主能力查找令牌与条目快照；没有返回 None。
    pub fn find_capability(
        &self,
        workspace_id: &WorkspaceId,
        capability: &HostCapability,
    ) -> Option<(Token, TokenIdentity)> {
        for (token, entry) in &self.entries {
            if entry.workspace_id() == Some(workspace_id) && entry.capability() == Some(capability)
            {
                return Some((token.clone(), entry.clone()));
            }
        }
        None
    }

    /// 返回某工作区全部宿主能力令牌与条目快照。
    pub fn capability_entries(&self, workspace_id: &WorkspaceId) -> Vec<(Token, TokenIdentity)> {
        let mut items: Vec<(Token, TokenIdentity)> = Vec::new();
        for (token, entry) in &self.entries {
            if entry.workspace_id() == Some(workspace_id) && entry.is_capability() {
                items.push((token.clone(), entry.clone()));
            }
        }
        items
    }

    /// 列出全部 Solo/Weblet 窗口运行态，供托盘与窗口查询。
    pub fn solo_windows(&self) -> Vec<SoloWindowRuntime> {
        let mut items: Vec<SoloWindowRuntime> = Vec::new();
        for entry in self.entries.values() {
            if let Some(runtime) = entry.solo_window() {
                items.push(runtime.clone());
            }
        }
        items.sort_by(|left, right| left.domain.cmp(&right.domain));
        items
    }
}
