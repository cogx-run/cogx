//! 插件列表与状态操作：列表视图、收藏启停、导航栏/自动重载、源变更刷新与实例结束。

use super::super::view::build_plugin_view;
use crate::CogxError;
use crate::TokenIdentity;
use crate::contract::ErrorCode;
use crate::contract::PluginDetailView;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginView;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::plugin_domain;
use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WindowRequest;
use crate::runtime::workspace::WorkspaceRuntime;
use std::sync::Arc;

impl CoreRuntime {
    /// 列出工作区插件资源：收藏条目按清单顺序在前，未收藏的已安装插件按名称在后。
    pub fn list_plugins(&self, workspace_id: &WorkspaceId) -> anyhow::Result<Vec<PluginView>> {
        let runtime = self.workspace_runtime(workspace_id)?;
        runtime.rescan()?;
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
        Ok(views)
    }

    /// 收藏或取消收藏插件；取消收藏会结束正在运行的实例。
    pub fn set_plugin_favorite(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        favorited: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        if favorited {
            let source = plugin_id.source()?;
            let plugin_name = plugin_id.plugin_name()?;
            let mut store = runtime
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.add_favorite(source, plugin_name)?;
        } else {
            let removed = {
                let mut store = runtime
                    .store
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                store.remove_favorite(plugin_id)?
            };
            if removed {
                self.terminate_plugin_instance(workspace_id, plugin_id);
            }
        }
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.manage",
            "FAVORITE_UPDATED",
            Some(format!("favorited={favorited}").as_str()),
        );
        Ok(view)
    }

    /// 启用或禁用插件；禁用会结束正在运行的实例，配置与数据保留。
    pub fn set_plugin_enabled(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        enabled: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let source = plugin_id.source()?;
        if source.is_built_in() {
            if runtime.scanned_plugin(plugin_id).is_none() {
                return Err(CogxError::not_found("plugin is not installed").into());
            }
        } else {
            let has_entry = {
                let store = runtime
                    .store
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                store
                    .entry(plugin_id)
                    .map(|item| item.favorited)
                    .unwrap_or(false)
            };
            if !has_entry {
                return Err(
                    CogxError::new(ErrorCode::NotSupported, "plugin is not favorited").into(),
                );
            }
        }
        {
            let mut store = runtime
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.set_enabled(plugin_id, enabled)?;
        }
        if !enabled {
            self.terminate_plugin_instance(workspace_id, plugin_id);
        }
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.manage",
            "ENABLED_UPDATED",
            Some(format!("enabled={enabled}").as_str()),
        );
        Ok(view)
    }

    /// 设置导航栏用户覆盖开关；写入 plugins.json，并向运行中的页面即时推送挂载或卸载。
    pub fn set_plugin_navbar(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        navbar: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        {
            let mut store = runtime
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.set_navbar(plugin_id, navbar)?;
        }
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        self.event_sink
            .push_injection_change(self, workspace_id, plugin_id, navbar);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.manage",
            "NAVBAR_UPDATED",
            Some(format!("navbar={navbar}").as_str()),
        );
        Ok(view)
    }

    /// 设置插件的源码变化自动重载开关；不影响授权与运行实例。
    pub fn set_plugin_auto_reload(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        auto_reload: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        {
            let mut store = runtime
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.set_auto_reload(plugin_id, auto_reload)?;
        }
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.manage",
            "AUTO_RELOAD_UPDATED",
            Some(format!("auto_reload={auto_reload}").as_str()),
        );
        Ok(view)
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
        let mut targets: Vec<(WorkspaceId, PluginId)> = Vec::new();
        {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for entry in tokens.plugin_instances() {
                let matched = entry.source.as_ref() == Some(source_id);
                if !matched {
                    continue;
                }
                let (Some(workspace_id), Some(plugin_id)) =
                    (entry.workspace_id.clone(), entry.plugin_id())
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

    /// 关闭插件实例；插件保持启用与收藏状态，下次打开会重新登记实例。
    pub fn close_plugin(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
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
        let runtime = self.workspace_runtime(workspace_id)?;
        runtime.rescan()?;
        self.build_plugin_view_for(&runtime, workspace_id, plugin_id)
    }

    /// 基于已扫描的运行时构建单个插件资源，不再触发全量扫描或图标读取。
    pub(super) fn build_plugin_view_for(
        &self,
        runtime: &WorkspaceRuntime,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        let entry = runtime.entry(plugin_id);
        let scanned = runtime.scanned_plugin(plugin_id);
        let favorited = entry.as_ref().map(|item| item.favorited).unwrap_or(false);
        if scanned.is_none() && !favorited {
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
        let runtime = self.workspace_runtime(workspace_id)?;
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
        if let Some(instance) = &terminated
            && instance.plugin_mode == Some(PluginMode::Solo)
        {
            self.request_window(WindowRequest::CloseSolo {
                domain: domain.clone(),
            });
        }
        terminated
    }
}
