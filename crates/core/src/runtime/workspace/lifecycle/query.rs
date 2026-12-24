//! 工作区查询与启动计划：打开状态、视图组装、显示名、空闲判断与启动排序。

use super::StartupPlan;
use super::plugin_title;
use crate::CogxError;
use crate::contract::StartupMode;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::contract::WorkspaceView;
use crate::runtime::state::CoreRuntime;
use crate::runtime::workspace::WorkspaceRuntime;
use cogx_fs as fs;
use std::path::PathBuf;
use std::sync::Arc;

impl CoreRuntime {
    /// 取已打开工作区的运行时；未打开返回 NOT_FOUND。
    pub fn workspace_runtime(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<Arc<WorkspaceRuntime>> {
        let workspaces = self.workspace.runtimes();
        match workspaces.get(workspace_id) {
            Some(runtime) => Ok(Arc::clone(runtime)),
            None => Err(CogxError::not_found("workspace is not open").into()),
        }
    }

    /// 列出全局工作区，并标记每个工作区当前是否已打开。
    pub fn list_workspaces(&self) -> anyhow::Result<Vec<WorkspaceView>> {
        let registry = self.workspace.registry();
        let workspaces = self.workspace.runtimes();
        let mut views = Vec::new();
        for record in registry.records() {
            let open = workspaces.contains_key(&record.workspace_id);
            views.push(self.workspace_view(record, open));
        }
        Ok(views)
    }

    /// 判断工作区是否已打开。
    pub fn is_workspace_open(&self, workspace_id: &WorkspaceId) -> bool {
        let workspaces = self.workspace.runtimes();
        workspaces.contains_key(workspace_id)
    }

    /// 组装工作区视图：补齐主题色、失效状态、插件名称列表与偏好。
    pub fn workspace_view(&self, record: &WorkspaceRecord, open: bool) -> WorkspaceView {
        let missing = match fs::metadata(&record.path) {
            Ok(metadata) => !metadata.is_dir(),
            Err(_) => true,
        };
        let meta = crate::read_workspace_meta(PathBuf::from(&record.path).as_path());
        let plugin_titles = self.workspace_plugin_titles(record);
        WorkspaceView::from_record_details(record, open, missing, plugin_titles, &meta.preferences)
    }

    // 收集工作区可识别的插件展示名称：已打开用运行时快照，未打开扫描本地私有目录与内置目录。
    fn workspace_plugin_titles(&self, record: &WorkspaceRecord) -> Vec<String> {
        let mut items: Vec<(String, String)> = Vec::new();
        {
            let workspaces = self.workspace.runtimes();
            if let Some(runtime) = workspaces.get(&record.workspace_id) {
                let scanned = runtime.scanned_snapshot();
                let mut names: Vec<(String, String)> = Vec::new();
                for plugin in scanned.values() {
                    names.push((
                        plugin.plugin_name.as_str().to_string(),
                        plugin_title(&plugin.meta.title, plugin.plugin_name.as_str()),
                    ));
                }
                names.sort_by(|left, right| left.0.cmp(&right.0));
                return names.into_iter().map(|(_, title)| title).collect();
            }
        }
        let root = PathBuf::from(&record.path);
        if let Ok(plugins) = crate::scan_plugins(&root.join(".cogx").join("plugins")) {
            for plugin in plugins {
                items.push((
                    plugin.plugin_name.as_str().to_string(),
                    plugin_title(&plugin.meta.title, plugin.plugin_name.as_str()),
                ));
            }
        }
        if !self.built_in_root.as_os_str().is_empty()
            && let Ok(plugins) = crate::scan_prefixed_plugins(
                &self.built_in_root,
                Some(&crate::contract::SourceId::built_in()),
            )
        {
            for plugin in plugins {
                items.push((
                    plugin.plugin_name.as_str().to_string(),
                    plugin_title(&plugin.meta.title, plugin.plugin_name.as_str()),
                ));
            }
        }
        items.sort_by(|left, right| left.0.cmp(&right.0));
        items.into_iter().map(|(_, title)| title).collect()
    }

    /// 读取工作区显示名；未登记时退回短 ID，用于通知与确认窗口的来源标注。
    pub fn workspace_display_name(&self, workspace_id: &WorkspaceId) -> String {
        let registry = self.workspace.registry();
        for record in registry.records() {
            if &record.workspace_id == workspace_id {
                return record.name.clone();
            }
        }
        workspace_id.as_str().to_string()
    }

    /// 判断工作区是否已空闲：运行时存在，且没有运行中的插件实例与存活的归属窗口。
    pub fn workspace_is_idle(&self, workspace_id: &WorkspaceId) -> bool {
        let has_runtime = {
            let workspaces = self.workspace.runtimes();
            workspaces.contains_key(workspace_id)
        };
        if !has_runtime {
            return false;
        }
        !self.has_running_instances(workspace_id) && !self.has_live_workspace_windows(workspace_id)
    }

    /// 按启动偏好计算本次启动要打开的工作区与是否显示控制中心。
    ///
    /// 思路：恢复模式先放最后打开的工作区；开启批量拉起时再按登记顺序追加勾选项。
    pub fn startup_plan(&self) -> StartupPlan {
        let settings = self.settings.get();
        let (last_id, batch_ids) = {
            let registry = self.workspace.registry();
            let last_id = registry
                .last_opened_record()
                .map(|record| record.workspace_id);
            let mut batch_ids: Vec<WorkspaceId> = Vec::new();
            for record in registry.records() {
                if record.open_on_startup {
                    batch_ids.push(record.workspace_id.clone());
                }
            }
            (last_id, batch_ids)
        };
        let mut workspace_ids: Vec<WorkspaceId> = Vec::new();
        if settings.startup_mode == StartupMode::RestoreLastWorkspace
            && let Some(last) = &last_id
        {
            workspace_ids.push(last.clone());
        }
        if settings.batch_startup_enabled {
            for id in batch_ids {
                if !workspace_ids.contains(&id) {
                    workspace_ids.push(id);
                }
            }
        }
        let show_control_window = match settings.startup_mode {
            StartupMode::OpenControlCenter => true,
            StartupMode::RestoreLastWorkspace => last_id.is_none(),
        };
        StartupPlan {
            workspace_ids,
            show_control_window,
        }
    }
}
