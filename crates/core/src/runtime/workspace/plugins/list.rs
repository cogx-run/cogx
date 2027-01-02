//! 插件列表与状态操作：列表视图、添加到工作区启停、导航栏/自动重载、源变更刷新与实例结束。

use super::super::view::build_plugin_view;
use crate::CogxError;
use crate::TokenIdentity;
use crate::contract::PluginDetailView;
use crate::contract::PluginId;
use crate::contract::PluginMeta;
use crate::contract::PluginMode;
use crate::contract::PluginPermissions;
use crate::contract::PluginView;
use crate::contract::SoloMeta;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::lock_recover;
use crate::plugin_domain;
use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WindowRequest;
use crate::runtime::workspace::WorkspaceRuntime;
use std::sync::Arc;

impl CoreRuntime {
    /// 重扫工作区代码并恢复旧版误标为未添加的挂载源记录；返回恢复条数。
    fn reconcile_runtime_plugins(
        &self,
        runtime: &WorkspaceRuntime,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<usize> {
        runtime.rescan()?;
        let changed = runtime.restore_downgraded_mount_added()?;
        if changed > 0 {
            self.logger.log_system(
                "info",
                Some(workspace_id),
                None,
                "workspace.plugins",
                "MOUNT_ADDED_RESTORED",
                Some(format!("count={changed}").as_str()),
            );
        }
        Ok(changed)
    }

    /// 校对指定工作区插件记录：重扫代码并恢复旧版误标为未添加的挂载源记录。
    pub fn reconcile_workspace_plugins(&self, workspace_id: &WorkspaceId) -> anyhow::Result<usize> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        self.reconcile_runtime_plugins(&runtime, workspace_id)
    }

    /// 对全部已登记工作区执行一次插件目录校对，并通知打开的窗口刷新；返回修整条数合计。
    pub fn reconcile_all_workspaces_plugins(&self) -> usize {
        let records = {
            let registry = self.workspace.registry();
            registry.records().to_vec()
        };
        let mut total = 0usize;
        for record in records {
            let workspace_id = record.workspace_id.clone();
            let runtime = match self.workspace_data_runtime(&workspace_id) {
                Ok(value) => value,
                Err(error) => {
                    self.logger.log_system(
                        "warn",
                        Some(&workspace_id),
                        None,
                        "workspace.plugins",
                        "RECONCILE_FAILED",
                        Some(error.to_string().as_str()),
                    );
                    continue;
                }
            };
            let was_open = self.has_workspace_runtime(&workspace_id);
            match self.reconcile_runtime_plugins(&runtime, &workspace_id) {
                Ok(changed) => {
                    total += changed;
                    if was_open || changed > 0 {
                        self.notify_plugins_changed(&workspace_id);
                    }
                }
                Err(error) => self.logger.log_system(
                    "warn",
                    Some(&workspace_id),
                    None,
                    "workspace.plugins",
                    "RECONCILE_FAILED",
                    Some(error.to_string().as_str()),
                ),
            }
        }
        total
    }

    /// 列出工作区插件资源：进入前先校对目录，已添加条目按清单顺序在前，未添加的已安装插件按名称在后。
    pub fn list_plugins(&self, workspace_id: &WorkspaceId) -> anyhow::Result<Vec<PluginView>> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        self.reconcile_runtime_plugins(&runtime, workspace_id)?;
        let targets = runtime.ordered_targets();
        let mut views: Vec<PluginView> = Vec::new();
        for target in &targets {
            views.push(build_plugin_view(
                workspace_id,
                &target.plugin_id,
                target.entry.as_ref(),
                target.scanned.as_ref(),
            )?);
        }
        // 已登记 GitHub 源的插件即使本机尚未安装，也加入列表供安装并添加。
        for (source_id, record) in self.mount_sources().github_sources() {
            for entry in &record.entries {
                if entry.kind != "plugin" {
                    continue;
                }
                let Ok(plugin_name) = crate::contract::PluginName::parse(&entry.id) else {
                    continue;
                };
                let plugin_id = PluginId::from_parts(&source_id, &plugin_name);
                if views.iter().any(|item| item.plugin_id == plugin_id) {
                    continue;
                }
                let meta = PluginMeta {
                    title: if entry.title.trim().is_empty() {
                        plugin_name.as_str().to_string()
                    } else {
                        entry.title.clone()
                    },
                    description: entry.description.clone(),
                    version: entry.version.clone(),
                    keywords: entry.keywords.clone(),
                    author: record.author.clone(),
                    icon: None,
                    default_mode: PluginMode::Dock,
                    navbar: false,
                    solo: SoloMeta::default(),
                    weblet: None,
                    permissions: PluginPermissions::default(),
                    config: serde_json::json!({}),
                    shortcuts: Vec::new(),
                };
                views.push(PluginView {
                    plugin_id: plugin_id.clone(),
                    source: source_id.clone(),
                    plugin_name: plugin_name.clone(),
                    installed: false,
                    domain: plugin_domain(&plugin_name, &source_id, workspace_id),
                    icon_path: None,
                    meta: Some(meta),
                    record: None,
                });
            }
        }
        Ok(views)
    }

    /// 挂载源登记变化后重新扫描全部已打开工作区并通知宿主前端刷新。
    pub fn rescan_open_workspaces(&self) {
        let runtimes: Vec<(WorkspaceId, Arc<WorkspaceRuntime>)> = {
            let workspaces = self.workspace.runtimes();
            let mut items: Vec<(WorkspaceId, Arc<WorkspaceRuntime>)> = Vec::new();
            for (workspace_id, runtime) in workspaces.iter() {
                items.push((workspace_id.clone(), Arc::clone(runtime)));
            }
            items
        };
        for (workspace_id, runtime) in runtimes {
            match runtime.rescan() {
                Ok(()) => self.notify_plugins_changed(&workspace_id),
                Err(error) => self.logger.log_system(
                    "warn",
                    Some(&workspace_id),
                    None,
                    "workspace.plugins",
                    "RESCAN_FAILED",
                    Some(error.to_string().as_str()),
                ),
            }
        }
    }

    /// 结束指定挂载来源在全部工作区里的运行实例（移除挂载源时使用）。
    pub fn terminate_instances_for_source(&self, source_id: &SourceId) {
        self.clear_wallpaper_slots_for_source(source_id);
        let mut targets: Vec<(WorkspaceId, PluginId)> = Vec::new();
        {
            let tokens = lock_recover(&self.tokens);
            for entry in tokens.plugin_instances() {
                let matched = entry.source() == Some(source_id);
                if !matched {
                    continue;
                }
                let (Some(workspace_id), Some(plugin_id)) =
                    (entry.workspace_id().cloned(), entry.plugin_id())
                else {
                    continue;
                };
                let pair = (workspace_id, plugin_id);
                if !targets.contains(&pair) {
                    targets.push(pair);
                }
            }
        }
        for (workspace_id, plugin_id) in targets {
            self.terminate_plugin_instance(&workspace_id, &plugin_id);
            self.notify_plugins_changed(&workspace_id);
        }
    }

    /// 关闭插件实例；插件保持启用与添加到工作区状态，下次打开会重新登记实例。
    pub fn close_plugin(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        self.terminate_plugin_instance(workspace_id, plugin_id);
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.lifecycle",
            "CLOSED",
            None,
        );
        Ok(view)
    }

    /// 取单个插件的最新资源；找不到时返回 `NOT_FOUND`。
    pub fn plugin_view(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        self.build_plugin_view_for(&runtime, workspace_id, plugin_id)
    }

    /// 基于已扫描的运行时构建单个插件资源，不再触发全量扫描或图标读取。
    pub(crate) fn build_plugin_view_for(
        &self,
        runtime: &WorkspaceRuntime,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        let entry = runtime.entry(plugin_id);
        let scanned = runtime.scanned_plugin(plugin_id);
        let added = entry.as_ref().map(|item| item.added).unwrap_or(false);
        if scanned.is_none() && !added {
            return Err(CogxError::not_found("plugin not found in workspace").into());
        }
        build_plugin_view(workspace_id, plugin_id, entry.as_ref(), scanned.as_ref())
    }

    /// 读取插件详情：原始资源加说明书原文；同一请求只扫描一次。
    pub fn plugin_detail(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginDetailView> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let plugin = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
        let readme = runtime
            .scanned_plugin(plugin_id)
            .and_then(|item| item.readme);
        Ok(PluginDetailView { plugin, readme })
    }

    /// 结束指定插件标识对应的运行实例，不存在时静默返回；Solo 实例同时请求关闭独立窗口。
    pub fn terminate_plugin_instance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> Option<TokenIdentity> {
        let source = plugin_id.source().ok()?;
        let plugin_name = plugin_id.plugin_name().ok()?;
        let domain = plugin_domain(&plugin_name, &source, workspace_id);
        let terminated = self.terminate_instance(&domain, None, false, |_| {});
        if let Some(instance) = &terminated {
            match instance.plugin_mode() {
                Some(PluginMode::Solo) => {
                    // 令牌条目已随实例结束移除，窗口标签必须在移除前从返回的旧条目里取出。
                    let window_label = instance
                        .solo_window()
                        .map(|window| window.label.clone())
                        .or_else(|| instance.window_label().map(str::to_string));
                    if let Some(window_label) = window_label {
                        self.request_window(WindowRequest::CloseSolo {
                            domain: domain.clone(),
                            window_label,
                        });
                    }
                }
                Some(PluginMode::Wallpaper) => {
                    if let Some(display_id) = instance.display_id() {
                        let window_label = instance.window_label().unwrap_or_default().to_string();
                        if !window_label.is_empty() {
                            self.request_window(WindowRequest::CloseWallpaper { window_label });
                        }
                        let _ =
                            self.with_wallpaper_slots(|store| store.set_running(display_id, false));
                    }
                }
                _ => {}
            }
        }
        // 插件实例结束时同步移除它的工作区标签页。
        self.remove_plugin_tab(workspace_id, plugin_id);
        terminated
    }
}
