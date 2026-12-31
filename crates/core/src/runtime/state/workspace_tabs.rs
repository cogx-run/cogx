//! 工作区标签页运行时入口：文件打开解析、标签打开/关闭/激活与 `tab.changed` 推送。
//!
//! 标签页状态保存在各工作区运行时内存里，由 Rust 独占写入；前端只读取结果与订阅推送。

use crate::CogxError;
use crate::contract::HOST_EVENT_WORKSPACE_TABS;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PresetId;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceTabKind;
use crate::contract::WorkspaceTabView;
use crate::contract::WorkspaceTabsResult;
use crate::identity::HostCapability;
use crate::lock_recover;
use crate::runtime::workspace::WorkspaceRuntime;
use serde_json::json;

use super::CoreRuntime;

impl CoreRuntime {
    /// 读取工作区标签页：首次读取时按运行中的嵌入预设与 Dock 插件补出初始标签。
    pub fn workspace_tabs_list(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkspaceTabsResult> {
        let runtime = self.workspace_runtime(workspace_id)?;
        self.ensure_initial_tabs(workspace_id, &runtime);
        let guard = lock_recover(&runtime.tabs);
        Ok(guard.view())
    }

    /// 打开工作区文件标签：校验路径存在后解析处理器、打开或激活标签并推送变化。
    pub fn workspace_open_file(
        &self,
        workspace_id: &WorkspaceId,
        path: &str,
    ) -> anyhow::Result<WorkspaceTabsResult> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let validated = crate::file::validate_explorer_relative_path(path)?;
        let canonical_root = cogx_fs::canonicalize(runtime.root()).map_err(|error| {
            CogxError::internal(format!("failed to resolve workspace root: {error}"))
        })?;
        let resolved = crate::file::resolve_within_root(&canonical_root, &validated)?;
        let metadata = match cogx_fs::metadata(&resolved) {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(CogxError::not_found("workspace file not found").into());
            }
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect workspace file: {error}"
                ))
                .into());
            }
        };
        if !metadata.is_file() {
            return Err(CogxError::invalid_argument("workspace path is not a file").into());
        }
        let name = validated
            .rsplit('/')
            .next()
            .unwrap_or(validated.as_str())
            .to_string();
        let tab_id = format!("file:{validated}");
        let tab = WorkspaceTabView {
            tab_id: tab_id.clone(),
            kind: WorkspaceTabKind::File,
            title: name,
            path: Some(validated),
            plugin_id: None,
            preset_id: None,
            renderer: "builtin.preview".to_string(),
            editable: false,
        };
        let (changed, view) = {
            let mut guard = lock_recover(&runtime.tabs);
            let changed = guard.open_tab(tab, true);
            (changed, guard.view())
        };
        if changed {
            self.logger().log_system(
                "info",
                Some(workspace_id),
                None,
                "workspace.tabs",
                "OPENED",
                Some(format!("tab_id={tab_id} renderer=builtin.preview").as_str()),
            );
            self.broadcast_workspace_tabs(workspace_id, &view);
        }
        Ok(view)
    }

    /// 激活指定标签页并推送变化；标签不存在时返回当前视图。
    pub fn workspace_tab_activate(
        &self,
        workspace_id: &WorkspaceId,
        tab_id: &str,
    ) -> anyhow::Result<WorkspaceTabsResult> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let (changed, view) = {
            let mut guard = lock_recover(&runtime.tabs);
            let changed = guard.activate(tab_id);
            (changed, guard.view())
        };
        if changed {
            self.logger().log_system(
                "info",
                Some(workspace_id),
                None,
                "workspace.tabs",
                "ACTIVATED",
                Some(format!("tab_id={tab_id}").as_str()),
            );
            self.broadcast_workspace_tabs(workspace_id, &view);
        }
        Ok(view)
    }

    /// 关闭指定标签页：插件标签同步结束实例，预设标签同步关闭预设，文件标签只移除标签。
    pub fn workspace_tab_close(
        &self,
        workspace_id: &WorkspaceId,
        tab_id: &str,
    ) -> anyhow::Result<WorkspaceTabsResult> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let removed = {
            let mut guard = lock_recover(&runtime.tabs);
            guard.close(tab_id)
        };
        let Some(tab) = removed else {
            let guard = lock_recover(&runtime.tabs);
            return Ok(guard.view());
        };
        let kind_text = match tab.kind {
            WorkspaceTabKind::File => "file",
            WorkspaceTabKind::Plugin => "plugin",
            WorkspaceTabKind::Preset => "preset",
        };
        self.logger().log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.tabs",
            "CLOSED",
            Some(format!("tab_id={} kind={kind_text}", tab.tab_id).as_str()),
        );
        match tab.kind {
            WorkspaceTabKind::File => {}
            WorkspaceTabKind::Plugin => {
                if let Some(raw) = tab.plugin_id.as_deref()
                    && let Ok(plugin_id) = PluginId::parse(raw)
                {
                    self.terminate_plugin_instance(workspace_id, &plugin_id);
                    self.notify_plugins_changed(workspace_id);
                }
            }
            WorkspaceTabKind::Preset => {
                if let Some(raw) = tab.preset_id.as_deref()
                    && let Ok(preset_id) = PresetId::parse(raw)
                {
                    // 标签已移除；预设收尾失败只记警告日志，不把错误吞成静默。
                    if let Err(error) = self.close_preset(workspace_id, &preset_id) {
                        self.logger().log_system(
                            "warn",
                            Some(workspace_id),
                            None,
                            "workspace.tabs",
                            "PRESET_CLOSE_FAILED",
                            Some(error.to_string().as_str()),
                        );
                    }
                }
            }
        }
        let view = {
            let guard = lock_recover(&runtime.tabs);
            guard.view()
        };
        self.broadcast_workspace_tabs(workspace_id, &view);
        Ok(view)
    }

    /// 打开或激活插件标签；工作区运行时不存在时忽略。
    pub(crate) fn ensure_plugin_tab(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        title: &str,
        activate: bool,
    ) -> bool {
        let runtime = {
            let runtimes = self.workspace.runtimes();
            runtimes.get(workspace_id).cloned()
        };
        let Some(runtime) = runtime else {
            return false;
        };
        let tab = WorkspaceTabView {
            tab_id: format!("plugin:{}", plugin_id.as_str()),
            kind: WorkspaceTabKind::Plugin,
            title: if title.is_empty() {
                plugin_id.as_str().to_string()
            } else {
                title.to_string()
            },
            path: None,
            plugin_id: Some(plugin_id.as_str().to_string()),
            preset_id: None,
            renderer: "builtin.plugin".to_string(),
            editable: false,
        };
        let (changed, view) = {
            let mut guard = lock_recover(&runtime.tabs);
            let changed = guard.open_tab(tab, activate);
            (changed, guard.view())
        };
        if changed {
            self.broadcast_workspace_tabs(workspace_id, &view);
        }
        changed
    }

    /// 打开或激活预设标签；工作区运行时不存在时忽略。
    pub(crate) fn ensure_preset_tab(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
        title: &str,
        activate: bool,
    ) -> bool {
        let runtime = {
            let runtimes = self.workspace.runtimes();
            runtimes.get(workspace_id).cloned()
        };
        let Some(runtime) = runtime else {
            return false;
        };
        let tab = WorkspaceTabView {
            tab_id: format!("preset:{}", preset_id.as_str()),
            kind: WorkspaceTabKind::Preset,
            title: if title.is_empty() {
                preset_id.as_str().to_string()
            } else {
                title.to_string()
            },
            path: None,
            plugin_id: None,
            preset_id: Some(preset_id.as_str().to_string()),
            renderer: "builtin.preset".to_string(),
            editable: false,
        };
        let (changed, view) = {
            let mut guard = lock_recover(&runtime.tabs);
            let changed = guard.open_tab(tab, activate);
            (changed, guard.view())
        };
        if changed {
            self.broadcast_workspace_tabs(workspace_id, &view);
        }
        changed
    }

    /// 按预设标识查找名称后打开或激活预设标签，供预设聚焦复用。
    pub(crate) fn ensure_preset_tab_by_id(&self, workspace_id: &WorkspaceId, preset_id: &PresetId) {
        let runtime = {
            let runtimes = self.workspace.runtimes();
            runtimes.get(workspace_id).cloned()
        };
        let Some(runtime) = runtime else {
            return;
        };
        let title = {
            let store = lock_recover(&runtime.preset_store);
            store.get(preset_id).map(|preset| preset.name.clone())
        };
        let Some(title) = title else {
            return;
        };
        self.ensure_preset_tab(workspace_id, preset_id, &title, true);
    }

    /// 移除指定插件的标签并推送变化。
    pub(crate) fn remove_plugin_tab(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        let runtime = {
            let runtimes = self.workspace.runtimes();
            runtimes.get(workspace_id).cloned()
        };
        let Some(runtime) = runtime else {
            return;
        };
        let view = {
            let mut guard = lock_recover(&runtime.tabs);
            if !guard.remove_plugin(plugin_id) {
                return;
            }
            guard.view()
        };
        self.broadcast_workspace_tabs(workspace_id, &view);
    }

    /// 移除指定预设的标签并推送变化。
    pub(crate) fn remove_preset_tab(&self, workspace_id: &WorkspaceId, preset_id: &PresetId) {
        let runtime = {
            let runtimes = self.workspace.runtimes();
            runtimes.get(workspace_id).cloned()
        };
        let Some(runtime) = runtime else {
            return;
        };
        let view = {
            let mut guard = lock_recover(&runtime.tabs);
            if !guard.remove_preset(preset_id) {
                return;
            }
            guard.view()
        };
        self.broadcast_workspace_tabs(workspace_id, &view);
    }

    // 首次读取标签列表时补出运行中的嵌入预设与 Dock 插件标签；只执行一次。
    pub(crate) fn ensure_initial_tabs(
        &self,
        workspace_id: &WorkspaceId,
        runtime: &WorkspaceRuntime,
    ) {
        let already = {
            let guard = lock_recover(&runtime.tabs);
            guard.initialized()
        };
        if already {
            return;
        }
        let mut tabs: Vec<WorkspaceTabView> = Vec::new();
        let capabilities = {
            let tokens = lock_recover(&self.tokens);
            tokens.capability_entries(workspace_id)
        };
        for (_, entry) in capabilities {
            if !entry.embedded() {
                continue;
            }
            let Some(HostCapability::Preset(preset_id)) = entry.capability() else {
                continue;
            };
            let title = {
                let store = lock_recover(&runtime.preset_store);
                store
                    .get(preset_id)
                    .map(|preset| preset.name.clone())
                    .unwrap_or_default()
            };
            tabs.push(preset_tab_view(preset_id, &title));
        }
        let instances: Vec<(PluginId, PluginMode, Option<PresetId>)> = {
            let tokens = lock_recover(&self.tokens);
            let mut items: Vec<(PluginId, PluginMode, Option<PresetId>)> = Vec::new();
            for entry in tokens.plugin_instances() {
                if entry.workspace_id() != Some(workspace_id) {
                    continue;
                }
                let Some(plugin_id) = entry.plugin_id() else {
                    continue;
                };
                let Some(mode) = entry.plugin_mode() else {
                    continue;
                };
                if mode != PluginMode::Dock || entry.preset_id().is_some() {
                    continue;
                }
                items.push((plugin_id, mode, entry.preset_id().cloned()));
            }
            items
        };
        for (plugin_id, _, _) in instances {
            let title = runtime
                .scanned_plugin(&plugin_id)
                .map(|plugin| plugin.meta.title.clone())
                .unwrap_or_default();
            tabs.push(plugin_tab_view(&plugin_id, &title));
        }
        let mut guard = lock_recover(&runtime.tabs);
        if guard.initialized() {
            return;
        }
        guard.open_initial(tabs);
        guard.mark_initialized();
    }

    // 向所有宿主窗口推送当前工作区的标签页快照；前端按 workspace_id 过滤。
    pub(crate) fn broadcast_workspace_tabs(
        &self,
        workspace_id: &WorkspaceId,
        result: &WorkspaceTabsResult,
    ) {
        self.broadcast_host_event(
            HOST_EVENT_WORKSPACE_TABS,
            json!({
                "workspace_id": workspace_id.as_str(),
                "tabs": result.items.clone(),
                "active_tab_id": result.active_tab_id.clone(),
            }),
        );
    }
}

// 构造插件标签视图。
fn plugin_tab_view(plugin_id: &PluginId, title: &str) -> WorkspaceTabView {
    WorkspaceTabView {
        tab_id: format!("plugin:{}", plugin_id.as_str()),
        kind: WorkspaceTabKind::Plugin,
        title: if title.is_empty() {
            plugin_id.as_str().to_string()
        } else {
            title.to_string()
        },
        path: None,
        plugin_id: Some(plugin_id.as_str().to_string()),
        preset_id: None,
        renderer: "builtin.plugin".to_string(),
        editable: false,
    }
}

// 构造预设标签视图。
fn preset_tab_view(preset_id: &PresetId, title: &str) -> WorkspaceTabView {
    WorkspaceTabView {
        tab_id: format!("preset:{}", preset_id.as_str()),
        kind: WorkspaceTabKind::Preset,
        title: if title.is_empty() {
            preset_id.as_str().to_string()
        } else {
            title.to_string()
        },
        path: None,
        plugin_id: None,
        preset_id: Some(preset_id.as_str().to_string()),
        renderer: "builtin.preset".to_string(),
        editable: false,
    }
}
