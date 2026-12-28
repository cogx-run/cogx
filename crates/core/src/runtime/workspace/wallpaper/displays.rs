//! 壁纸镜像显示器视图、跨工作区归属与配置标记读写。

use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;

use crate::CogxError;
use crate::contract::DEFAULT_WALLPAPER_SCALE_PERCENT;
use crate::contract::ErrorCode;
use crate::contract::MAX_WALLPAPER_SCALE_PERCENT;
use crate::contract::MIN_WALLPAPER_SCALE_PERCENT;
use crate::contract::PluginId;
use crate::contract::WallpaperDisplayView;
use crate::contract::WallpaperMonitor;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::lock_recover;
use crate::plugin::ScannedPlugin;
use crate::runtime::state::CoreRuntime;
use crate::workspace::read_workspace_meta;
use crate::workspace::write_workspace_meta;

impl CoreRuntime {
    /// 组装壁纸镜像页面所需的显示器视图：显示器信息、当前工作区配置与运行归属。
    pub fn wallpaper_displays(
        &self,
        workspace_id: &WorkspaceId,
        monitors: &[WallpaperMonitor],
    ) -> anyhow::Result<Vec<WallpaperDisplayView>> {
        let records = {
            let registry = self.workspace.registry();
            if registry.record_or_not_found(workspace_id).is_err() {
                return Err(CogxError::not_found("workspace not found").into());
            }
            registry.records().to_vec()
        };
        let current_record = records
            .iter()
            .find(|record| &record.workspace_id == workspace_id)
            .cloned()
            .ok_or_else(|| CogxError::not_found("workspace not found"))?;
        let current_meta = read_workspace_meta(Path::new(&current_record.path));
        let running: HashMap<String, (WorkspaceId, PluginId)> = {
            let tokens = lock_recover(&self.tokens);
            let mut map: HashMap<String, (WorkspaceId, PluginId)> = HashMap::new();
            for entry in tokens.wallpaper_instances() {
                let (Some(display_id), Some(ws), Some(plugin_id)) = (
                    entry.wallpaper_display_id().map(str::to_string),
                    entry.workspace_id().cloned(),
                    entry.plugin_id(),
                ) else {
                    continue;
                };
                map.insert(display_id, (ws, plugin_id));
            }
            map
        };
        let mut other_owners: HashMap<String, WorkspaceId> = HashMap::new();
        for record in &records {
            if &record.workspace_id == workspace_id {
                continue;
            }
            let meta = read_workspace_meta(Path::new(&record.path));
            for config in &meta.preferences.wallpapers {
                if config.plugin_id.trim().is_empty() {
                    continue;
                }
                other_owners.insert(config.display_id.clone(), record.workspace_id.clone());
            }
        }
        let mut views: Vec<WallpaperDisplayView> = Vec::new();
        for monitor in monitors {
            let config = current_meta
                .preferences
                .wallpapers
                .iter()
                .find(|item| item.display_id == monitor.display_id);
            let selected_plugin = config.and_then(|item| {
                let trimmed = item.plugin_id.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            });
            let scale_percent = config
                .map(|item| item.scale_percent)
                .filter(|value| is_valid_scale(*value))
                .unwrap_or(DEFAULT_WALLPAPER_SCALE_PERCENT);
            let running_entry = running.get(&monitor.display_id);
            let owner_workspace = if selected_plugin.is_some() {
                Some(workspace_id.clone())
            } else if let Some((ws, _)) = running_entry {
                Some(ws.clone())
            } else {
                other_owners.get(&monitor.display_id).cloned()
            };
            let owner_workspace_name = owner_workspace.as_ref().and_then(|id| {
                records
                    .iter()
                    .find(|record| &record.workspace_id == id)
                    .map(|record| record.name.clone())
            });
            views.push(WallpaperDisplayView {
                display_id: monitor.display_id.clone(),
                name: monitor.name.clone(),
                primary: monitor.primary,
                x: monitor.x,
                y: monitor.y,
                width: monitor.width,
                height: monitor.height,
                scale_factor: monitor.scale_factor,
                plugin_id: selected_plugin,
                scale_percent,
                running: running_entry.is_some(),
                running_plugin_id: running_entry
                    .map(|(_, plugin_id)| plugin_id.as_str().to_string()),
                owner_workspace_id: owner_workspace.as_ref().map(|id| id.as_str().to_string()),
                owner_workspace_name,
            });
        }
        Ok(views)
    }

    // 读取指定显示器当前运行的壁纸实例关键信息：工作区与插件。
    pub(super) fn running_wallpaper_on_display(
        &self,
        display_id: &str,
    ) -> Option<(WorkspaceId, PluginId)> {
        let tokens = lock_recover(&self.tokens);
        let (_, entry) = tokens.find_wallpaper_by_display(display_id)?;
        let workspace_id = entry.workspace_id().cloned()?;
        let plugin_id = entry.plugin_id()?;
        Some((workspace_id, plugin_id))
    }

    // 清理其他工作区里同一显示器的壁纸配置，实现“最后设置者胜出”。
    pub(super) fn clear_other_wallpaper_owners(
        &self,
        workspace_id: &WorkspaceId,
        display_id: &str,
    ) {
        let records: Vec<WorkspaceRecord> = {
            let registry = self.workspace.registry();
            registry.records().to_vec()
        };
        for record in records {
            if &record.workspace_id == workspace_id {
                continue;
            }
            let root = PathBuf::from(&record.path);
            let mut meta = read_workspace_meta(&root);
            let before = meta.preferences.wallpapers.len();
            meta.preferences
                .wallpapers
                .retain(|item| item.display_id != display_id);
            if meta.preferences.wallpapers.len() != before {
                let _ = write_workspace_meta(&root, &meta);
            }
        }
    }

    // 关闭某工作区配置里指定显示器的运行标记；文件不存在或无变化时静默。
    pub(crate) fn set_workspace_wallpaper_running(
        &self,
        workspace_id: &WorkspaceId,
        display_id: &str,
        running: bool,
    ) -> bool {
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)
        };
        let Ok(record) = record else {
            return false;
        };
        let root = PathBuf::from(&record.path);
        let mut meta = read_workspace_meta(&root);
        let mut changed = false;
        for config in &mut meta.preferences.wallpapers {
            if config.display_id == display_id && config.running != running {
                config.running = running;
                changed = true;
            }
        }
        if changed && let Err(error) = write_workspace_meta(&root, &meta) {
            self.logger.log_system(
                "warn",
                Some(workspace_id),
                None,
                "wallpaper.lifecycle",
                "META_SAVE_FAILED",
                Some(error.to_string().as_str()),
            );
        }
        changed
    }

    // 没有任何运行实例时兜底清理各工作区里该显示器的 running 标记。
    pub(super) fn clear_display_running_flags(&self, display_id: &str) {
        let records: Vec<WorkspaceRecord> = {
            let registry = self.workspace.registry();
            registry.records().to_vec()
        };
        for record in records {
            self.set_workspace_wallpaper_running(&record.workspace_id, display_id, false);
        }
    }

    // 校验壁纸目标插件：必须已安装、非 Weblet、已启用；非内置插件还要求已收藏。
    pub(super) fn validate_wallpaper_plugin(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<ScannedPlugin> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = runtime
            .scanned_plugin(plugin_id)
            .ok_or_else(|| CogxError::not_found("plugin is not installed"))?;
        if scanned.meta.weblet.is_some() {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "weblet plugin cannot run as wallpaper",
            )
            .into());
        }
        let source = plugin_id.source()?;
        let is_built_in = source.is_built_in();
        let entry = runtime.entry(plugin_id);
        let enabled = match &entry {
            Some(item) => item.enabled,
            None => is_built_in,
        };
        if !enabled {
            return Err(CogxError::new(ErrorCode::NotSupported, "plugin is disabled").into());
        }
        if !is_built_in {
            let favorited = entry.as_ref().map(|item| item.favorited).unwrap_or(false);
            if !favorited {
                return Err(
                    CogxError::new(ErrorCode::NotSupported, "plugin is not favorited").into(),
                );
            }
        }
        Ok(scanned)
    }
}

// 校验显式传入的缩放比例范围。
pub(super) fn validate_wallpaper_scale(value: u32) -> anyhow::Result<()> {
    if !is_valid_scale(value) {
        return Err(CogxError::invalid_argument(format!(
            "wallpaper scale must be between {MIN_WALLPAPER_SCALE_PERCENT} and {MAX_WALLPAPER_SCALE_PERCENT}"
        ))
        .into());
    }
    Ok(())
}

// 缩放比例是否在允许范围内。
pub(super) fn is_valid_scale(value: u32) -> bool {
    (MIN_WALLPAPER_SCALE_PERCENT..=MAX_WALLPAPER_SCALE_PERCENT).contains(&value)
}
