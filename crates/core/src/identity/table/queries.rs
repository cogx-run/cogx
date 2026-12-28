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

    /// 返回某工作区运行中的插件标识（按字典序）；壁纸镜像不计入交互插件集合。
    pub fn running_plugin_ids(&self, workspace_id: &WorkspaceId) -> Vec<PluginId> {
        let mut ids: Vec<PluginId> = Vec::new();
        for entry in self.entries.values() {
            if entry.is_plugin()
                && !entry.is_wallpaper()
                && entry.workspace_id() == Some(workspace_id)
                && let Some(plugin_id) = entry.plugin_id()
            {
                ids.push(plugin_id);
            }
        }
        ids.sort();
        ids
    }

    /// 返回全部壁纸镜像条目快照（按域名排序），供生命周期管理与配置列表查询。
    pub fn wallpaper_instances(&self) -> Vec<TokenIdentity> {
        let mut items: Vec<TokenIdentity> = Vec::new();
        for entry in self.entries.values() {
            if entry.is_wallpaper() {
                items.push(entry.clone());
            }
        }
        items.sort_by_key(|entry| entry.domain().unwrap_or_default());
        items
    }

    /// 按显示器短 ID 查找正在运行的壁纸镜像令牌与条目快照。
    pub fn find_wallpaper_by_display(&self, display_id: &str) -> Option<(Token, TokenIdentity)> {
        for (token, entry) in &self.entries {
            if entry.is_wallpaper() && entry.wallpaper_display_id() == Some(display_id) {
                return Some((token.clone(), entry.clone()));
            }
        }
        None
    }

    /// 按工作区与插件标识查找对应显示器的壁纸镜像令牌与条目快照。
    pub fn find_wallpaper(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        display_id: &str,
    ) -> Option<(Token, TokenIdentity)> {
        let source = plugin_id.source().ok()?;
        let plugin_name = plugin_id.plugin_name().ok()?;
        let domain =
            super::super::wallpaper_domain(&plugin_name, &source, workspace_id, display_id);
        let (token, entry) = self.find_by_domain(&domain)?;
        if !entry.is_wallpaper() {
            return None;
        }
        Some((token, entry))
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
