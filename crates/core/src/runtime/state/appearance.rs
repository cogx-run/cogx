//! 外观管理：主题与 UI 的扫描、选择、克隆、删除与热切换。
//!
//! Core 只做校验、持久化、分发与清理；主题列表的兼容过滤与界面展示由前端完成。

use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use cogx_fs as fs;

use crate::contract::DEFAULT_UI_ID;
use crate::contract::ErrorCode;
use crate::contract::ThemeDetailView;
use crate::contract::ThemeScheduleConfig;
use crate::contract::ThemeView;
use crate::contract::UiDetailView;
use crate::contract::UiView;
use crate::contract::WorkspaceId;
use crate::error::CogxError;
use crate::file::copy_directory_tree;
use crate::plugin::backup::snapshot_plugin_source;
use crate::runtime::state::CoreRuntime;
use crate::theme::ScannedTheme;
use crate::theme::find_theme;
use crate::theme::read_theme_readme;
use crate::theme::remove_theme_from_schedule;
use crate::theme::scan_themes;
use crate::time::now_unix_ms;
use crate::ui::find_ui;
use crate::ui::read_ui_readme;
use crate::ui::scan_uis;
use crate::ui::validate_ui_directory;
use crate::workspace::COGX_DIR_NAME;
use crate::workspace::read_workspace_meta;
use crate::workspace::write_workspace_meta;

impl CoreRuntime {
    /// 内置资源根目录（`assets/`）；未配置内置插件根时为空。
    fn built_in_assets_root(&self) -> Option<PathBuf> {
        if self.built_in_root.as_os_str().is_empty() {
            return None;
        }
        self.built_in_root.parent().map(Path::to_path_buf)
    }

    /// 全局根目录（`~/.cogx_global/`），由 settings.json 所在目录推导。
    fn global_root(&self) -> Option<PathBuf> {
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
            .map(|root| root.join("themes"))
            .unwrap_or_default()
    }

    /// 全局 UI 根目录 `~/.cogx_global/ui/`。
    pub fn global_ui_root(&self) -> PathBuf {
        self.global_root()
            .map(|root| root.join("ui"))
            .unwrap_or_default()
    }

    /// 工作区私有主题根目录 `<工作区>/.cogx/themes/`。
    pub fn workspace_theme_root(&self, workspace_id: &WorkspaceId) -> anyhow::Result<PathBuf> {
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)?
        };
        Ok(PathBuf::from(&record.path)
            .join(COGX_DIR_NAME)
            .join("themes"))
    }

    /// 列出主题：工作区场景包含内置、全局与工作区私有；控制中心场景只含内置与全局。
    pub fn list_themes(
        &self,
        workspace_id: Option<&WorkspaceId>,
    ) -> anyhow::Result<Vec<ThemeView>> {
        let workspace_root = match workspace_id {
            Some(id) => Some(self.workspace_theme_root(id)?),
            None => None,
        };
        let themes = scan_themes(
            &self.built_in_theme_root(),
            &self.global_theme_root(),
            workspace_root.as_deref(),
        );
        Ok(themes.iter().map(ScannedTheme::to_view).collect())
    }

    /// 列出 UI 资源：内置与全局 UI，不标记启用项（由前端对比 settings.ui）。
    pub fn list_uis(&self) -> Vec<UiView> {
        scan_uis(&self.built_in_ui_root(), &self.global_ui_root())
            .iter()
            .map(|ui| ui.to_view())
            .collect()
    }

    /// 读取主题详情：主题资源加说明书原文。
    pub fn theme_detail(
        &self,
        workspace_id: Option<&WorkspaceId>,
        theme_id: &str,
    ) -> anyhow::Result<ThemeDetailView> {
        let theme = self.find_visible_theme(workspace_id, theme_id)?;
        let readme = read_theme_readme(&theme.directory, &theme.meta);
        Ok(ThemeDetailView {
            theme: theme.to_view(),
            readme,
        })
    }

    /// 读取 UI 详情：UI 资源加说明书原文。
    pub fn ui_detail(&self, ui_id: &str) -> anyhow::Result<UiDetailView> {
        let ui = find_ui(&self.built_in_ui_root(), &self.global_ui_root(), ui_id)
            .ok_or_else(|| CogxError::not_found(format!("ui not found: {ui_id}")))?;
        let readme = read_ui_readme(&ui.directory);
        Ok(UiDetailView {
            ui: ui.to_view(),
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
                    "theme-changed",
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
                    "theme-changed",
                    serde_json::json!({ "workspace_id": null, "theme": trimmed }),
                );
                self.event_sink.push_theme_change(self, None);
            }
        }
        Ok(())
    }

    /// 切换 UI：校验页面入口；失败时重置回内置默认 UI 并清空所有主题。
    pub fn select_ui(&self, ui_id: &str) -> anyhow::Result<()> {
        let trimmed = ui_id.trim();
        let ui = find_ui(&self.built_in_ui_root(), &self.global_ui_root(), trimmed);
        let valid = match &ui {
            Some(found) => validate_ui_directory(&found.directory).is_ok(),
            None => false,
        };
        if !valid {
            self.reset_ui_to_default()?;
            return Err(CogxError::new(
                ErrorCode::NotFound,
                format!("ui package is incomplete or missing: {trimmed}"),
            )
            .into());
        }
        self.settings.switch_ui(trimmed)?;
        self.clear_all_themes()?;
        self.logger.log_system(
            "info",
            None,
            None,
            "ui.select",
            "UPDATED",
            Some(format!("ui={trimmed}").as_str()),
        );
        Ok(())
    }

    /// 启动时校验当前 UI：缺失或页面不全时重置回内置默认 UI 并清空所有主题。
    pub fn ensure_active_ui_valid(&self) -> anyhow::Result<()> {
        let active = self.settings.get().ui;
        let ui = find_ui(&self.built_in_ui_root(), &self.global_ui_root(), &active);
        let valid = match &ui {
            Some(found) => validate_ui_directory(&found.directory).is_ok(),
            None => false,
        };
        if valid {
            return Ok(());
        }
        self.reset_ui_to_default()?;
        Err(CogxError::new(
            ErrorCode::NotFound,
            format!("ui package is incomplete or missing: {active}"),
        )
        .into())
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
        let themes_root = PathBuf::from(&record.path)
            .join(COGX_DIR_NAME)
            .join("themes");
        fs::create_dir_all(&themes_root)?;
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for item in scan_themes(
            &self.built_in_theme_root(),
            &self.global_theme_root(),
            Some(&themes_root),
        ) {
            if item.scope == crate::theme::ThemeScope::Workspace {
                taken.insert(item.theme_name.as_str().to_string());
            }
        }
        let new_name =
            crate::plugin::clean::resolve_unique_plugin_name(theme.theme_name.as_str(), &taken);
        let target = themes_root.join(&new_name);
        if let Err(error) = copy_directory_tree(&theme.directory, &target) {
            let _ = fs::remove_dir_all(&target);
            return Err(error);
        }
        let new_theme_id = format!("local.{new_name}");
        let new_theme = find_theme(
            &self.built_in_theme_root(),
            &self.global_theme_root(),
            Some(&themes_root),
            &new_theme_id,
        )
        .ok_or_else(|| CogxError::internal("cloned theme cannot be loaded"))?;
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "theme.clone",
            "CLONED",
            Some(format!("from={theme_id} to={new_theme_id}").as_str()),
        );
        Ok(new_theme.to_view())
    }

    /// 删除主题：内置不可删；删除前快照到 `backups/themes/<theme-id>/`，并清空引用它的选择。
    pub fn delete_theme(
        &self,
        workspace_id: Option<&WorkspaceId>,
        theme_id: &str,
    ) -> anyhow::Result<()> {
        let theme = self.find_visible_theme(workspace_id, theme_id)?;
        if theme.scope == crate::theme::ThemeScope::BuiltIn {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "built-in theme cannot be deleted",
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
                let backup_root = root
                    .join(COGX_DIR_NAME)
                    .join("backups")
                    .join("themes")
                    .join(&theme.theme_id);
                snapshot_plugin_source(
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
                    "theme-changed",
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
                let backup_root = global_root
                    .join("backups")
                    .join("themes")
                    .join(&theme.theme_id);
                snapshot_plugin_source(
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
                    "theme-changed",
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

    // 重置为内置默认 UI 并清空所有主题选择。
    fn reset_ui_to_default(&self) -> anyhow::Result<()> {
        self.settings.switch_ui(DEFAULT_UI_ID)?;
        self.clear_all_themes()?;
        self.logger.log_system(
            "warn",
            None,
            None,
            "ui.select",
            "RESET_DEFAULT",
            Some(format!("ui={DEFAULT_UI_ID}").as_str()),
        );
        Ok(())
    }

    // 清空控制中心与所有工作区的主题选择及主题时间表。
    fn clear_all_themes(&self) -> anyhow::Result<()> {
        self.settings.set_theme("")?;
        let control_schedule = self.settings.get().theme_schedule;
        if control_schedule.enabled || !control_schedule.rules.is_empty() {
            self.settings
                .set_theme_schedule(ThemeScheduleConfig::default())?;
        }
        let records = {
            let registry = self.workspace.registry();
            registry.records().to_vec()
        };
        for record in records {
            let root = PathBuf::from(&record.path);
            let mut meta = read_workspace_meta(&root);
            let theme_cleared = !meta.preferences.theme.is_empty();
            let schedule_changed = meta.preferences.theme_schedule.enabled
                || !meta.preferences.theme_schedule.rules.is_empty();
            if !theme_cleared && !schedule_changed {
                continue;
            }
            meta.preferences.theme.clear();
            meta.preferences.theme_schedule = ThemeScheduleConfig::default();
            write_workspace_meta(&root, &meta)?;
            if theme_cleared {
                self.broadcast_host_event(
                    "theme-changed",
                    serde_json::json!({ "workspace_id": record.workspace_id.as_str(), "theme": "" }),
                );
                self.event_sink
                    .push_theme_change(self, Some(&record.workspace_id));
            }
        }
        Ok(())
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
                    "theme-changed",
                    serde_json::json!({ "workspace_id": record.workspace_id.as_str(), "theme": "" }),
                );
                self.event_sink
                    .push_theme_change(self, Some(&record.workspace_id));
            }
        }
        Ok(())
    }
}
