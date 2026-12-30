//! 外观管理：主题与 UI 的扫描、选择、克隆、删除与热切换。
//!
//! Core 只做校验、持久化、分发与清理；主题列表的兼容过滤与界面展示由前端完成。

use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use cogx_fs as fs;

use crate::contract::ErrorCode;
use crate::contract::ThemeDetailView;
use crate::contract::ThemeView;
use crate::contract::WorkspaceId;
use crate::error::CogxError;
use crate::file::DirectoryRollback;
use crate::file::copy_directory_tree;
use crate::plugin::backup::snapshot_source;
use crate::runtime::state::CoreRuntime;
use crate::theme::ScannedTheme;
use crate::theme::find_theme;
use crate::theme::read_theme_readme;
use crate::theme::remove_theme_from_schedule;
use crate::theme::scan_themes;
use crate::time::now_unix_ms;
use crate::ui::find_ui;
use crate::workspace::read_workspace_meta;
use crate::workspace::write_workspace_meta;

mod ui;

impl CoreRuntime {
    /// 内置资源根目录（`assets/`）；未配置内置插件根时为空。
    fn built_in_assets_root(&self) -> Option<PathBuf> {
        if self.built_in_root.as_os_str().is_empty() {
            return None;
        }
        self.built_in_root.parent().map(Path::to_path_buf)
    }

    /// 全局根目录（`~/.cogx_global/`），由 settings.json 所在目录推导。
    pub(crate) fn global_root(&self) -> Option<PathBuf> {
        self.settings.path().parent().map(Path::to_path_buf)
    }

    /// 内置主题根目录 `assets/themes/`。
    pub fn built_in_theme_root(&self) -> PathBuf {
        self.built_in_assets_root()
            .map(|root| root.join("themes"))
            .unwrap_or_default()
    }

    /// 内置 UI 根目录 `assets/ui/`。
    pub fn built_in_ui_root(&self) -> PathBuf {
        self.built_in_assets_root()
            .map(|root| root.join("ui"))
            .unwrap_or_default()
    }

    /// 全局主题根目录 `~/.cogx_global/themes/`。
    pub fn global_theme_root(&self) -> PathBuf {
        self.global_root()
            .map(|root| crate::asset::AssetKind::Theme.global_content_root(&root))
            .unwrap_or_default()
    }

    /// 全局 UI 根目录 `~/.cogx_global/ui/`。
    pub fn global_ui_root(&self) -> PathBuf {
        self.global_root()
            .map(|root| crate::asset::AssetKind::Ui.global_content_root(&root))
            .unwrap_or_default()
    }

    /// 工作区私有主题根目录 `<工作区>/.cogx/themes/`。
    pub fn workspace_theme_root(&self, workspace_id: &WorkspaceId) -> anyhow::Result<PathBuf> {
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)?
        };
        Ok(crate::asset::AssetKind::Theme.workspace_content_root(Path::new(&record.path)))
    }

    /// 挂载源主题根：登记目录即主题根，目录名即主题名。
    fn mount_theme_roots(&self) -> Vec<(crate::contract::SourceId, PathBuf)> {
        self.mount_sources.roots()
    }

    /// 列出主题：工作区场景包含内置、全局、挂载源与工作区私有；控制中心场景包含内置、全局与挂载源。
    pub fn list_themes(
        &self,
        workspace_id: Option<&WorkspaceId>,
    ) -> anyhow::Result<Vec<ThemeView>> {
        let workspace_root = match workspace_id {
            Some(id) => Some(self.workspace_theme_root(id)?),
            None => None,
        };
        let mount_roots = self.mount_theme_roots();
        let themes = scan_themes(
            &self.built_in_theme_root(),
            &self.global_theme_root(),
            workspace_root.as_deref(),
            &mount_roots,
        );
        let mut views: Vec<ThemeView> = Vec::new();
        for theme in &themes {
            let preview = self
                .theme_preview_cache
                .preview_for_theme(&theme.directory, &theme.meta);
            views.push(theme.to_view_with_preview(preview));
        }
        views.sort_by(|left, right| left.theme_id.cmp(&right.theme_id));
        Ok(views)
    }

    /// 默认基调色阶预览：读取内置 `themes/cogx-base.css` 并缓存，供主题页展示默认基调卡片。
    pub fn base_theme_preview(&self) -> crate::contract::ThemePreviewView {
        let Some(assets_root) = self.built_in_assets_root() else {
            return crate::theme::default_base_preview();
        };
        let base_css = assets_root.join("themes").join("cogx-base.css");
        self.theme_preview_cache.preview_for_base(&base_css)
    }

    /// 读取主题详情：主题资源加说明书原文。
    pub fn theme_detail(
        &self,
        workspace_id: Option<&WorkspaceId>,
        theme_id: &str,
    ) -> anyhow::Result<ThemeDetailView> {
        let theme = self.find_visible_theme(workspace_id, theme_id)?;
        let readme = read_theme_readme(&theme.directory, &theme.meta);
        let preview = self
            .theme_preview_cache
            .preview_for_theme(&theme.directory, &theme.meta);
        Ok(ThemeDetailView {
            theme: theme.to_view_with_preview(preview),
            readme,
        })
    }

    /// 选择主题：控制中心写 settings.json，工作区写 workspace.json 的 preferences.theme。
    pub fn select_theme(
        &self,
        workspace_id: Option<&WorkspaceId>,
        theme_id: &str,
    ) -> anyhow::Result<()> {
        let trimmed = theme_id.trim();
        if !trimmed.is_empty() {
            let theme = self.find_visible_theme(workspace_id, trimmed)?;
            self.ensure_theme_ui_compatible(&theme)?;
        }
        match workspace_id {
            Some(id) => {
                let record = {
                    let registry = self.workspace.registry();
                    registry.record_or_not_found(id)?
                };
                let root = PathBuf::from(&record.path);
                let mut meta = read_workspace_meta(&root);
                meta.preferences.theme = trimmed.to_string();
                write_workspace_meta(&root, &meta)?;
                self.logger.log_system(
                    "info",
                    Some(id),
                    None,
                    "theme.select",
                    "UPDATED",
                    Some(format!("theme={trimmed}").as_str()),
                );
                self.broadcast_host_event(
                    crate::contract::HOST_EVENT_THEME_CHANGED,
                    serde_json::json!({ "workspace_id": id.as_str(), "theme": trimmed }),
                );
                self.event_sink.push_theme_change(self, Some(id));
            }
            None => {
                self.settings.set_theme(trimmed)?;
                self.logger.log_system(
                    "info",
                    None,
                    None,
                    "theme.select",
                    "UPDATED",
                    Some(format!("theme={trimmed}").as_str()),
                );
                self.broadcast_host_event(
                    crate::contract::HOST_EVENT_THEME_CHANGED,
                    serde_json::json!({ "workspace_id": null, "theme": trimmed }),
                );
                self.event_sink.push_theme_change(self, None);
            }
        }
        Ok(())
    }

    /// 把主题克隆到工作区私有目录；克隆后来源变为 local，重名自动追号。
    pub fn clone_theme(
        &self,
        workspace_id: &WorkspaceId,
        theme_id: &str,
    ) -> anyhow::Result<ThemeView> {
        let theme = self.find_visible_theme(Some(workspace_id), theme_id)?;
        if theme.scope == crate::theme::ThemeScope::Workspace {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "workspace theme cannot be cloned",
            )
            .into());
        }
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)?
        };
        let themes_root =
            crate::asset::AssetKind::Theme.workspace_content_root(Path::new(&record.path));
        fs::create_dir_all(&themes_root)?;
        let mut taken: BTreeSet<String> = BTreeSet::new();
        crate::plugin::clean::collect_occupied_names(&themes_root, None, &mut taken);
        let new_name =
            crate::plugin::clean::resolve_unique_plugin_name(theme.theme_name.as_str(), &taken);
        let target = themes_root.join(&new_name);
        if fs::symlink_metadata(&target).is_ok() {
            return Err(CogxError::invalid_argument(format!(
                "theme directory already exists: {new_name}"
            ))
            .into());
        }
        let mut rollback = DirectoryRollback::new();
        rollback.track(target.clone());
        copy_directory_tree(&theme.directory, &target)?;
        let new_theme_id = format!("local.{new_name}");
        let new_theme = find_theme(
            &self.built_in_theme_root(),
            &self.global_theme_root(),
            Some(&themes_root),
            &self.mount_theme_roots(),
            &new_theme_id,
        )
        .ok_or_else(|| CogxError::internal("cloned theme cannot be loaded"))?;
        rollback.commit();
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "theme.clone",
            "CLONED",
            Some(format!("from={theme_id} to={new_theme_id}").as_str()),
        );
        let preview = self
            .theme_preview_cache
            .preview_for_theme(&new_theme.directory, &new_theme.meta);
        Ok(new_theme.to_view_with_preview(preview))
    }

    /// 删除主题：内置不可删；删除前快照到 `backups/themes/<theme-id>/`，并清空引用它的选择。
    pub fn delete_theme(
        &self,
        workspace_id: Option<&WorkspaceId>,
        theme_id: &str,
    ) -> anyhow::Result<()> {
        let theme = self.find_visible_theme(workspace_id, theme_id)?;
        if matches!(
            theme.scope,
            crate::theme::ThemeScope::BuiltIn | crate::theme::ThemeScope::Mount
        ) {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "built-in or mounted theme cannot be deleted",
            )
            .into());
        }
        match workspace_id {
            Some(id) => {
                if theme.scope != crate::theme::ThemeScope::Workspace {
                    return Err(CogxError::new(
                        ErrorCode::NotSupported,
                        "only workspace themes can be deleted from workspace",
                    )
                    .into());
                }
                let record = {
                    let registry = self.workspace.registry();
                    registry.record_or_not_found(id)?
                };
                let root = PathBuf::from(&record.path);
                let backup_root = crate::asset::AssetKind::Theme
                    .workspace_target_backup_root(&root, &theme.theme_id);
                snapshot_source(
                    &backup_root,
                    &theme.directory,
                    now_unix_ms(),
                    &theme.meta.version,
                )?;
                fs::remove_dir_all(&theme.directory)?;
                let mut meta = read_workspace_meta(&root);
                let mut changed = false;
                if meta.preferences.theme == theme.theme_id {
                    meta.preferences.theme.clear();
                    changed = true;
                }
                if remove_theme_from_schedule(&mut meta.preferences.theme_schedule, &theme.theme_id)
                {
                    changed = true;
                }
                if changed {
                    write_workspace_meta(&root, &meta)?;
                }
                self.logger.log_system(
                    "info",
                    Some(id),
                    None,
                    "theme.delete",
                    "DELETED",
                    Some(format!("theme={}", theme.theme_id).as_str()),
                );
                self.broadcast_host_event(
                    crate::contract::HOST_EVENT_THEME_CHANGED,
                    serde_json::json!({ "workspace_id": id.as_str(), "theme": meta.preferences.theme }),
                );
                self.event_sink.push_theme_change(self, Some(id));
            }
            None => {
                if theme.scope != crate::theme::ThemeScope::Global {
                    return Err(CogxError::new(
                        ErrorCode::NotSupported,
                        "only global themes can be deleted from global management",
                    )
                    .into());
                }
                let global_root = self
                    .global_root()
                    .ok_or_else(|| CogxError::internal("global root is unavailable"))?;
                let backup_root = crate::asset::AssetKind::Theme
                    .global_target_backup_root(&global_root, &theme.theme_id);
                snapshot_source(
                    &backup_root,
                    &theme.directory,
                    now_unix_ms(),
                    &theme.meta.version,
                )?;
                fs::remove_dir_all(&theme.directory)?;
                if self.settings.get().theme == theme.theme_id {
                    self.settings.set_theme("")?;
                }
                let mut control_schedule = self.settings.get().theme_schedule;
                if remove_theme_from_schedule(&mut control_schedule, &theme.theme_id) {
                    self.settings.set_theme_schedule(control_schedule)?;
                }
                self.clear_workspace_theme_references(&theme.theme_id)?;
                self.logger.log_system(
                    "info",
                    None,
                    None,
                    "theme.delete",
                    "DELETED",
                    Some(format!("theme={}", theme.theme_id).as_str()),
                );
                self.broadcast_host_event(
                    crate::contract::HOST_EVENT_THEME_CHANGED,
                    serde_json::json!({ "workspace_id": null, "theme": "" }),
                );
                self.event_sink.push_theme_change(self, None);
            }
        }
        Ok(())
    }

    /// 解析工作区当前主题；未选择或主题不可用时返回 None。
    pub fn resolve_workspace_theme(&self, workspace_id: &WorkspaceId) -> Option<ScannedTheme> {
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id).ok()?
        };
        let root = PathBuf::from(&record.path);
        let theme_id = read_workspace_meta(&root).preferences.theme;
        if theme_id.trim().is_empty() {
            return None;
        }
        self.find_visible_theme(Some(workspace_id), &theme_id).ok()
    }

    /// 解析控制中心当前主题；未选择或主题不可用时返回 None。
    pub fn resolve_control_theme(&self) -> Option<ScannedTheme> {
        let theme_id = self.settings.get().theme;
        if theme_id.trim().is_empty() {
            return None;
        }
        self.find_visible_theme(None, &theme_id).ok()
    }

    /// 按可见范围解析指定主题，供主题资源路由与注入共用。
    pub fn resolve_visible_theme(
        &self,
        workspace_id: Option<&WorkspaceId>,
        theme_id: &str,
    ) -> Option<ScannedTheme> {
        self.find_visible_theme(workspace_id, theme_id).ok()
    }

    /// 按标识解析 UI 包。
    pub fn resolve_ui(&self, ui_id: &str) -> Option<crate::ui::ScannedUi> {
        find_ui(&self.built_in_ui_root(), &self.global_ui_root(), ui_id)
    }

    // 在可见范围内查找主题；工作区场景优先工作区私有，其次全局与内置。
    pub(super) fn find_visible_theme(
        &self,
        workspace_id: Option<&WorkspaceId>,
        theme_id: &str,
    ) -> anyhow::Result<ScannedTheme> {
        let workspace_root = match workspace_id {
            Some(id) => Some(self.workspace_theme_root(id)?),
            None => None,
        };
        find_theme(
            &self.built_in_theme_root(),
            &self.global_theme_root(),
            workspace_root.as_deref(),
            &self.mount_theme_roots(),
            theme_id,
        )
        .ok_or_else(|| CogxError::not_found(format!("theme not found: {theme_id}")).into())
    }

    // 校验主题与当前 UI 兼容：`ui` 含 `*` 或当前 UI 标识。
    pub(super) fn ensure_theme_ui_compatible(&self, theme: &ScannedTheme) -> anyhow::Result<()> {
        let active = self.settings.get().ui;
        let compatible = theme
            .meta
            .ui
            .iter()
            .any(|item| item == "*" || item == &active);
        if compatible {
            return Ok(());
        }
        Err(CogxError::new(
            ErrorCode::InvalidArgument,
            format!(
                "theme {} is not compatible with active ui {}",
                theme.theme_id, active
            ),
        )
        .into())
    }

    // 清空引用指定主题的工作区选择与时间表规则。
    fn clear_workspace_theme_references(&self, theme_id: &str) -> anyhow::Result<()> {
        let records = {
            let registry = self.workspace.registry();
            registry.records().to_vec()
        };
        for record in records {
            let root = PathBuf::from(&record.path);
            let mut meta = read_workspace_meta(&root);
            let mut theme_cleared = false;
            if meta.preferences.theme == theme_id {
                meta.preferences.theme.clear();
                theme_cleared = true;
            }
            let schedule_changed =
                remove_theme_from_schedule(&mut meta.preferences.theme_schedule, theme_id);
            if !theme_cleared && !schedule_changed {
                continue;
            }
            write_workspace_meta(&root, &meta)?;
            if theme_cleared {
                self.broadcast_host_event(
                    crate::contract::HOST_EVENT_THEME_CHANGED,
                    serde_json::json!({ "workspace_id": record.workspace_id.as_str(), "theme": "" }),
                );
                self.event_sink
                    .push_theme_change(self, Some(&record.workspace_id));
            }
        }
        Ok(())
    }
}
