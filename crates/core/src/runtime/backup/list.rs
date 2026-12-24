// 备份列表：按工作区、类别与目标标识收集插件与主题快照，并标记当前使用状态。

use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

use crate::CogxError;
use crate::contract::BackupKind;
use crate::contract::BackupView;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use crate::plugin::backup::list_backups;
use crate::runtime::state::CoreRuntime;
use crate::theme::meta::parse_theme_id;
use crate::theme::validate_theme_id;
use crate::workspace::read_workspace_meta;

impl CoreRuntime {
    /// 列出备份快照：可按工作区、类别与目标标识过滤；未指定工作区时附带全局主题备份。
    pub fn list_backups(
        &self,
        workspace_filter: Option<&WorkspaceId>,
        kind_filter: Option<BackupKind>,
        target_filter: Option<&str>,
    ) -> anyhow::Result<Vec<BackupView>> {
        let records = self.workspace.registry().records().to_vec();
        if let Some(filter) = workspace_filter
            && !records.iter().any(|item| &item.workspace_id == filter)
        {
            return Err(
                CogxError::not_found(format!("workspace not found: {}", filter.as_str())).into(),
            );
        }
        let running_plugins = self.running_plugin_pairs();
        let mut views: Vec<BackupView> = Vec::new();
        for record in &records {
            if let Some(filter) = workspace_filter
                && &record.workspace_id != filter
            {
                continue;
            }
            let workspace_root = Path::new(&record.path);
            if kind_filter != Some(BackupKind::Theme) {
                let plugin_root =
                    crate::asset::AssetKind::Plugin.workspace_backup_root(workspace_root);
                for (plugin_id, directory) in list_plugin_backup_dirs(&plugin_root) {
                    if let Some(filter) = target_filter
                        && plugin_id.as_str() != filter
                    {
                        continue;
                    }
                    let in_use = running_plugins
                        .iter()
                        .any(|(ws, pid)| ws == &record.workspace_id && pid == &plugin_id);
                    push_backup_views(
                        &mut views,
                        BackupKind::Plugin,
                        Some(record.workspace_id.clone()),
                        plugin_id.as_str(),
                        &directory,
                        in_use,
                    );
                }
            }
            if kind_filter != Some(BackupKind::Plugin) {
                let theme_root =
                    crate::asset::AssetKind::Theme.workspace_backup_root(workspace_root);
                let current_theme = read_workspace_meta(Path::new(&record.path))
                    .preferences
                    .theme;
                for (theme_id, directory) in list_theme_backup_dirs(&theme_root) {
                    if !is_workspace_theme_id(&theme_id) {
                        continue;
                    }
                    if let Some(filter) = target_filter
                        && theme_id != filter
                    {
                        continue;
                    }
                    let in_use = current_theme == theme_id;
                    push_backup_views(
                        &mut views,
                        BackupKind::Theme,
                        Some(record.workspace_id.clone()),
                        &theme_id,
                        &directory,
                        in_use,
                    );
                }
            }
        }
        if workspace_filter.is_none()
            && kind_filter != Some(BackupKind::Plugin)
            && let Some(global_root) = self.global_root()
        {
            let theme_root = crate::asset::AssetKind::Theme.global_backup_root(&global_root);
            let current_theme = self.settings.get().theme;
            for (theme_id, directory) in list_theme_backup_dirs(&theme_root) {
                if is_built_in_theme_id(&theme_id) {
                    continue;
                }
                if let Some(filter) = target_filter
                    && theme_id != filter
                {
                    continue;
                }
                let in_use = current_theme == theme_id;
                push_backup_views(
                    &mut views,
                    BackupKind::Theme,
                    None,
                    &theme_id,
                    &directory,
                    in_use,
                );
            }
        }
        views.sort_by(|left, right| {
            left.kind
                .cmp(&right.kind)
                .then_with(|| left.workspace_id.cmp(&right.workspace_id))
                .then_with(|| left.target_id.cmp(&right.target_id))
                .then_with(|| right.timestamp_ms.cmp(&left.timestamp_ms))
                .then_with(|| right.name.cmp(&left.name))
        });
        Ok(views)
    }

    // 当前运行中的插件实例集合（工作区与插件标识对）。
    fn running_plugin_pairs(&self) -> Vec<(WorkspaceId, PluginId)> {
        let tokens = self
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut items: Vec<(WorkspaceId, PluginId)> = Vec::new();
        for entry in tokens.plugin_instances() {
            if let (Some(workspace_id), Some(plugin_id)) =
                (entry.workspace_id().cloned(), entry.plugin_id())
            {
                items.push((workspace_id, plugin_id));
            }
        }
        items
    }
}

// 追加某个目标备份目录下的全部快照视图。
fn push_backup_views(
    views: &mut Vec<BackupView>,
    kind: BackupKind,
    workspace_id: Option<WorkspaceId>,
    target_id: &str,
    directory: &Path,
    in_use: bool,
) {
    for backup in list_backups(directory) {
        views.push(BackupView {
            kind,
            workspace_id: workspace_id.clone(),
            target_id: target_id.to_string(),
            name: backup.name,
            timestamp_ms: backup.timestamp_ms,
            version: backup.version,
            size_bytes: backup.size_bytes,
            in_use,
        });
    }
}

// 列出插件备份根目录下的合法插件子目录。
fn list_plugin_backup_dirs(root: &Path) -> Vec<(PluginId, PathBuf)> {
    let mut items: Vec<(PluginId, PathBuf)> = Vec::new();
    for (name, path) in list_child_dirs(root) {
        if let Ok(plugin_id) = PluginId::parse(&name) {
            items.push((plugin_id, path));
        }
    }
    items.sort_by(|left, right| left.0.cmp(&right.0));
    items
}

// 列出主题备份根目录下的合法主题子目录。
fn list_theme_backup_dirs(root: &Path) -> Vec<(String, PathBuf)> {
    let mut items: Vec<(String, PathBuf)> = Vec::new();
    for (name, path) in list_child_dirs(root) {
        if validate_theme_id(&name).is_ok() {
            items.push((name, path));
        }
    }
    items.sort_by(|left, right| left.0.cmp(&right.0));
    items
}

// 列出目录下的真实子目录名与路径，跳过符号链接与不可读项。
fn list_child_dirs(root: &Path) -> Vec<(String, PathBuf)> {
    let entries = match fs::read_dir(root) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let mut items: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let file_type = match entry.file_type() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !file_type.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(|value| value.to_string()) else {
            continue;
        };
        items.push((name, entry.path()));
    }
    items
}

// 判断主题标识是否属于工作区私有主题（来源为 local）。
fn is_workspace_theme_id(theme_id: &str) -> bool {
    match parse_theme_id(theme_id) {
        Ok((source, _)) => source.is_local(),
        Err(_) => false,
    }
}

// 判断主题标识是否来自内置来源。
fn is_built_in_theme_id(theme_id: &str) -> bool {
    match parse_theme_id(theme_id) {
        Ok((source, _)) => source.is_built_in(),
        Err(_) => false,
    }
}
