use cogx_core::contract::PresetId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::HostCapability;
use cogx_core::identity::Token;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;

use super::super::ServerState;

impl ServerState {
    /// 确保程序坞能力令牌存在并处于寄生主窗形态（不注入）。
    pub fn ensure_dock_embedded_capability(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<Token> {
        let label = cogx_core::address::workspace_label(workspace_id);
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
        let label = cogx_core::address::dock_window_label(workspace_id);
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
        let label = cogx_core::address::workspace_label(workspace_id);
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
        let label = cogx_core::address::preset_window_label(workspace_id, preset_id);
        self.ensure_capability(
            workspace_id,
            HostCapability::Preset(preset_id.clone()),
            WindowKind::Presets,
            label,
            false,
        )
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
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tokens.find_capability(workspace_id, &capability)
        };
        if let Some((token, old_entry)) = existing {
            let old_label = old_entry.window_label.clone();
            let was_window = !old_entry.embedded;
            {
                let mut tokens = self
                    .tokens
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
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
            let mut tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tokens.find_capability(workspace_id, &HostCapability::Preset(preset_id.clone()))
        };
        let Some((token, entry)) = found else {
            return false;
        };
        {
            let mut tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tokens.revoke(&token);
        }
        if !entry.embedded
            && let Some(label) = entry.window_label
        {
            self.cleanup_host_window_connections(&label);
        }
        true
    }

    /// 撤销工作区内全部宿主能力令牌（工作区关闭时清理）。
    pub fn revoke_workspace_capabilities(&self, workspace_id: &WorkspaceId) {
        let targets = {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tokens.capability_entries(workspace_id)
        };
        for (token, entry) in targets {
            {
                let mut tokens = self
                    .tokens
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                tokens.revoke(&token);
            }
            if !entry.embedded
                && let Some(label) = entry.window_label
            {
                self.cleanup_host_window_connections(&label);
            }
        }
    }

    /// 指定工作区是否仍有存活的宿主窗口令牌（工作区主窗或分屏预设窗）。
    pub(crate) fn has_live_workspace_windows(&self, workspace_id: &WorkspaceId) -> bool {
        let table = self
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for entry in table.all_entries() {
            if !entry.is_host_window() {
                continue;
            }
            let is_workspace_window = matches!(
                entry.window_kind,
                Some(WindowKind::Workspace | WindowKind::Dock | WindowKind::Presets)
            );
            if is_workspace_window && entry.workspace_id.as_ref() == Some(workspace_id) {
                return true;
            }
        }
        false
    }

    /// 指定工作区是否还有运行中的插件实例（含 Dock 与 Solo）。
    pub(crate) fn has_running_instances(&self, workspace_id: &WorkspaceId) -> bool {
        let table = self
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for entry in table.plugin_instances() {
            if entry.workspace_id.as_ref() == Some(workspace_id) {
                return true;
            }
        }
        false
    }

    /// 是否接入了真实 Tauri 窗口层；自动卸载工作区只在有窗口层时启用。
    pub(crate) fn has_tauri_window_layer(&self) -> bool {
        self.app_handle.is_some()
    }
}
