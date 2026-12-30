use crate::contract::PresetId;
use crate::contract::WorkspaceId;
use crate::identity::HostCapability;
use crate::identity::Token;
use crate::identity::TokenIdentity;
use crate::identity::WindowKind;

use super::super::CoreRuntime;
use crate::lock_recover;

impl CoreRuntime {
    /// 确保程序坞能力令牌存在并处于寄生主窗形态（不注入）。
    pub fn ensure_dock_embedded_capability(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<Token> {
        let label = crate::address::workspace_label(workspace_id);
        self.ensure_capability(
            workspace_id,
            HostCapability::Dock,
            WindowKind::Dock,
            label,
            true,
        )
    }

    /// 确保程序坞能力令牌进入独立 dock.html 窗口形态并返回注入令牌。
    pub fn ensure_dock_window_token(&self, workspace_id: &WorkspaceId) -> anyhow::Result<Token> {
        let label = crate::address::dock_window_label(workspace_id);
        self.ensure_capability(
            workspace_id,
            HostCapability::Dock,
            WindowKind::Dock,
            label,
            false,
        )
    }

    /// 确保分屏预设能力令牌进入寄生主窗形态（不注入）。
    pub fn ensure_preset_embedded_capability(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> anyhow::Result<Token> {
        let label = crate::address::workspace_label(workspace_id);
        self.ensure_capability(
            workspace_id,
            HostCapability::Preset(preset_id.clone()),
            WindowKind::Presets,
            label,
            true,
        )
    }

    /// 确保分屏预设能力令牌进入独立预设窗形态并返回注入令牌。
    pub fn ensure_preset_window_token(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> anyhow::Result<Token> {
        let label = crate::address::preset_window_label(workspace_id, preset_id);
        self.ensure_capability(
            workspace_id,
            HostCapability::Preset(preset_id.clone()),
            WindowKind::Presets,
            label,
            false,
        )
    }

    /// 确保分屏预设能力令牌进入壁纸窗口形态并返回注入令牌。
    pub fn ensure_preset_wallpaper_capability(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
        display_id: &str,
    ) -> anyhow::Result<Token> {
        let label = crate::address::wallpaper_window_label(display_id);
        let identity = TokenIdentity::host_capability(
            HostCapability::Preset(preset_id.clone()),
            WindowKind::Presets,
            Some(label),
            workspace_id.clone(),
            false,
        )
        .with_capability_display_id(display_id.to_string());
        let existing = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_capability(workspace_id, &HostCapability::Preset(preset_id.clone()))
        };
        if let Some((token, old_entry)) = existing {
            if old_entry.window_label().map(str::to_string)
                != Some(crate::address::wallpaper_window_label(display_id))
                && let Some(old_label) = old_entry.window_label()
            {
                self.cleanup_host_window_connections(old_label);
            }
            {
                let mut tokens = lock_recover(&self.tokens);
                tokens.update_entry(&token, |entry| {
                    *entry = identity;
                });
            }
            return Ok(token);
        }
        let token = {
            let mut tokens = lock_recover(&self.tokens);
            tokens.issue(identity)?
        };
        Ok(token)
    }

    // 按宿主能力写入或更新令牌条目；形态从独立窗口切回寄生时清理旧窗口连接。
    fn ensure_capability(
        &self,
        workspace_id: &WorkspaceId,
        capability: HostCapability,
        window_kind: WindowKind,
        window_label: String,
        embedded: bool,
    ) -> anyhow::Result<Token> {
        let identity = TokenIdentity::host_capability(
            capability.clone(),
            window_kind,
            Some(window_label),
            workspace_id.clone(),
            embedded,
        );
        let existing = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_capability(workspace_id, &capability)
        };
        if let Some((token, old_entry)) = existing {
            let old_label = old_entry.window_label().map(str::to_string);
            let was_window = !old_entry.embedded();
            {
                let mut tokens = lock_recover(&self.tokens);
                tokens.update_entry(&token, |entry| {
                    *entry = identity;
                });
            }
            if embedded
                && was_window
                && let Some(label) = old_label
            {
                self.cleanup_host_window_connections(&label);
            }
            return Ok(token);
        }
        let token = {
            let mut tokens = lock_recover(&self.tokens);
            tokens.issue(identity)?
        };
        Ok(token)
    }

    /// 撤销分屏预设能力令牌并清理其独立窗口连接；返回是否存在。
    pub fn revoke_preset_capability(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> bool {
        let found = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_capability(workspace_id, &HostCapability::Preset(preset_id.clone()))
        };
        let Some((token, entry)) = found else {
            return false;
        };
        {
            let mut tokens = lock_recover(&self.tokens);
            tokens.revoke(&token);
        }
        if !entry.embedded()
            && let Some(label) = entry.window_label()
        {
            self.cleanup_host_window_connections(label);
        }
        true
    }

    /// 撤销工作区内全部宿主能力令牌（工作区关闭时清理）。
    pub fn revoke_workspace_capabilities(&self, workspace_id: &WorkspaceId) {
        let targets = {
            let tokens = lock_recover(&self.tokens);
            tokens.capability_entries(workspace_id)
        };
        for (token, entry) in targets {
            {
                let mut tokens = lock_recover(&self.tokens);
                tokens.revoke(&token);
            }
            if !entry.embedded()
                && let Some(label) = entry.window_label()
            {
                self.cleanup_host_window_connections(label);
            }
        }
    }

    /// 指定工作区是否仍有存活的宿主窗口令牌（工作区主窗或分屏预设窗）。
    pub fn has_live_workspace_windows(&self, workspace_id: &WorkspaceId) -> bool {
        let table = lock_recover(&self.tokens);
        for entry in table.all_entries() {
            if !entry.is_host_window() {
                continue;
            }
            let is_workspace_window = matches!(
                entry.window_kind(),
                WindowKind::Workspace
                    | WindowKind::Dock
                    | WindowKind::Presets
                    | WindowKind::FilePreview
                    | WindowKind::Detail
            );
            if is_workspace_window && entry.workspace_id() == Some(workspace_id) {
                return true;
            }
        }
        false
    }

    /// 指定工作区的主窗（`workspace` 宿主窗口）是否仍存活；独立坞窗口与预设窗不计入。
    pub fn has_live_workspace_main_window(&self, workspace_id: &WorkspaceId) -> bool {
        let table = lock_recover(&self.tokens);
        for entry in table.all_entries() {
            if !entry.is_host_window() {
                continue;
            }
            if entry.window_kind() == WindowKind::Workspace
                && entry.workspace_id() == Some(workspace_id)
            {
                return true;
            }
        }
        false
    }

    /// 指定工作区内文件预览与详情窗口的标签列表（工作区关闭时关闭并回收）。
    pub fn workspace_auxiliary_window_labels(&self, workspace_id: &WorkspaceId) -> Vec<String> {
        let table = lock_recover(&self.tokens);
        let mut labels = Vec::new();
        for entry in table.all_entries() {
            if !entry.is_host_window() || entry.workspace_id() != Some(workspace_id) {
                continue;
            }
            if !matches!(
                entry.window_kind(),
                WindowKind::FilePreview | WindowKind::Detail
            ) {
                continue;
            }
            if let Some(label) = entry.window_label() {
                labels.push(label.to_string());
            }
        }
        labels
    }

    /// 指定工作区是否还有运行中的插件实例（含 Dock 与 Solo）。
    pub fn has_running_instances(&self, workspace_id: &WorkspaceId) -> bool {
        let table = lock_recover(&self.tokens);
        for entry in table.plugin_instances() {
            if entry.workspace_id() == Some(workspace_id) {
                return true;
            }
        }
        false
    }

    /// 是否接入真实窗口层；自动卸载工作区只在有窗口层时启用。
    pub fn has_tauri_window_layer(&self) -> bool {
        self.window_port.has_window_layer()
    }

    /// 是否已接入真实窗口层或窗口请求通道；用于决定打开主窗前是否登记 Opening 阶段。
    pub fn can_request_window(&self) -> bool {
        self.window_port.can_request_window()
    }
}
