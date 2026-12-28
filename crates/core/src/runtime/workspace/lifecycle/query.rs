//! 工作区查询与启动计划：打开状态、视图组装、显示名、空闲判断与启动排序。

use super::StartupPlan;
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

// 检查工作区 `.cogx/plugins` 是否存在非空插件目录，供插件工坊显示私有源。
fn workspace_has_private_plugins(root: &std::path::Path) -> bool {
    let plugins_root = root.join(".cogx").join("plugins");
    let Ok(entries) = cogx_fs::read_dir(&plugins_root) else {
        return false;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            return true;
        }
    }
    false
}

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

    /// 取工作区数据运行时：已打开直接用内存运行时，未打开则从本地磁盘临时加载。
    ///
    /// 设置、插件管理、导入与权限等本地数据读写不依赖工作区主窗是否打开；
    /// 写操作通过临时运行时的存储服务原子落盘，调用结束后临时运行时即可释放。
    pub fn workspace_data_runtime(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<Arc<WorkspaceRuntime>> {
        let existing = {
            let workspaces = self.workspace.runtimes();
            workspaces.get(workspace_id).cloned()
        };
        if let Some(runtime) = existing {
            return Ok(runtime);
        }
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)?
        };
        WorkspaceRuntime::load(
            record,
            Arc::clone(&self.mount_sources),
            self.built_in_root.clone(),
        )
    }

    /// 列出全局工作区，并标记每个工作区当前是否已打开（主窗已打开）。
    pub fn list_workspaces(&self) -> anyhow::Result<Vec<WorkspaceView>> {
        let registry = self.workspace.registry();
        let mut views = Vec::new();
        for record in registry.records() {
            let open = self.is_workspace_open(&record.workspace_id);
            views.push(self.workspace_view(record, open));
        }
        Ok(views)
    }

    /// 工作区运行时是否已加载；包含仅由 Solo 独立窗口按需加载、主窗尚未打开的情况。
    pub fn has_workspace_runtime(&self, workspace_id: &WorkspaceId) -> bool {
        let workspaces = self.workspace.runtimes();
        workspaces.contains_key(workspace_id)
    }

    /// 判断工作区主窗是否已打开。
    ///
    /// 运行时可能因 Solo 独立窗口而按需加载（延迟主窗），此时视为未打开；
    /// 未接入真实窗口层（单测）时按运行时是否加载判断。
    pub fn is_workspace_open(&self, workspace_id: &WorkspaceId) -> bool {
        if !self.has_workspace_runtime(workspace_id) {
            return false;
        }
        if self.workspace.is_window_opening(workspace_id) {
            return true;
        }
        if self.workspace.is_window_deferred(workspace_id) {
            return false;
        }
        if self.has_tauri_window_layer() {
            return self.has_live_workspace_main_window(workspace_id);
        }
        true
    }

    /// 组装工作区视图：只补齐失效状态与偏好，插件数量与标题由前端按需组合。
    pub fn workspace_view(&self, record: &WorkspaceRecord, open: bool) -> WorkspaceView {
        let missing = match fs::metadata(&record.path) {
            Ok(metadata) => !metadata.is_dir(),
            Err(_) => true,
        };
        let root = PathBuf::from(&record.path);
        let meta = crate::read_workspace_meta(root.as_path());
        let has_private_plugins = workspace_has_private_plugins(root.as_path());
        WorkspaceView::from_record_details(
            record,
            open,
            missing,
            &meta.preferences,
            has_private_plugins,
        )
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

    /// 检查目录是否可用于登记工作区：必须存在、是目录、不在点目录内且未被登记。
    pub fn check_workspace_directory(
        &self,
        directory: &str,
    ) -> crate::contract::WorkspacePathCheckResult {
        use crate::contract::WorkspacePathCheckResult;
        let invalid = |reason: &str| WorkspacePathCheckResult {
            valid: false,
            reason: Some(reason.to_string()),
        };
        let trimmed = directory.trim();
        if trimmed.is_empty() {
            return invalid("empty");
        }
        let path = std::path::Path::new(trimmed);
        let canonical = match cogx_fs::canonicalize(path) {
            Ok(value) => value,
            Err(_) => return invalid("not_found"),
        };
        let metadata = match cogx_fs::metadata(&canonical) {
            Ok(value) => value,
            Err(_) => return invalid("not_found"),
        };
        if !metadata.is_dir() {
            return invalid("not_directory");
        }
        if canonical.components().any(|component| {
            component
                .as_os_str()
                .to_str()
                .map(|name| name.starts_with('.') && name != "." && name != "..")
                .unwrap_or(false)
        }) {
            return invalid("dot_directory");
        }
        let key = canonical
            .to_string_lossy()
            .to_lowercase()
            .replace('\\', "/");
        let registry = self.workspace.registry();
        for record in registry.records() {
            if let Ok(existing) = cogx_fs::canonicalize(&record.path) {
                let existing_key = existing.to_string_lossy().to_lowercase().replace('\\', "/");
                if existing_key == key {
                    return invalid("duplicate");
                }
            }
        }
        WorkspacePathCheckResult {
            valid: true,
            reason: None,
        }
    }

    /// 读取插件展示标题；未安装或扫描失败时退回插件标识。
    pub fn plugin_display_title(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &crate::contract::PluginId,
    ) -> String {
        if let Ok(runtime) = self.workspace_data_runtime(workspace_id)
            && runtime.rescan().is_ok()
            && let Some(scanned) = runtime.scanned_plugin(plugin_id)
        {
            return scanned.meta.title;
        }
        plugin_id.as_str().to_string()
    }

    /// 弹窗来源标注：工作区名（ID）· 插件标题（ID），便于辨认且保留标识。
    pub fn plugin_source_label(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &crate::contract::PluginId,
    ) -> String {
        format!(
            "{}（{}） · {}（{}）",
            self.workspace_display_name(workspace_id),
            workspace_id.as_str(),
            self.plugin_display_title(workspace_id, plugin_id),
            plugin_id.as_str()
        )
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
        if self.workspace.is_window_opening(workspace_id) {
            return false;
        }
        !self.has_running_instances(workspace_id) && !self.has_live_workspace_windows(workspace_id)
    }

    /// 按启动偏好计算本次启动要打开的工作区与是否显示控制中心。
    ///
    /// 思路：恢复模式先放最后打开的工作区；勾选“随 CogX 启动”的工作区始终按登记顺序一并打开。
    pub fn startup_plan(&self) -> StartupPlan {
        let settings = self.settings.get();
        let (last_id, auto_ids) = {
            let registry = self.workspace.registry();
            let last_id = registry
                .last_opened_record()
                .map(|record| record.workspace_id);
            let mut auto_ids: Vec<WorkspaceId> = Vec::new();
            for record in registry.records() {
                if record.open_on_startup {
                    auto_ids.push(record.workspace_id.clone());
                }
            }
            (last_id, auto_ids)
        };
        let mut workspace_ids: Vec<WorkspaceId> = Vec::new();
        if settings.startup_mode == StartupMode::RestoreLastWorkspace
            && let Some(last) = &last_id
        {
            workspace_ids.push(last.clone());
        }
        for id in auto_ids {
            if !workspace_ids.contains(&id) {
                workspace_ids.push(id);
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
