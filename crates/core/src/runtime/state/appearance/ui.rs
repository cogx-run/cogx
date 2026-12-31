// UI 包管理：列表、详情、切换校验与重置回默认 UI，并清空全部主题选择。

use std::path::PathBuf;

use crate::contract::DEFAULT_UI_ID;
use crate::contract::ErrorCode;
use crate::contract::ThemeScheduleConfig;
use crate::contract::UiDetailView;
use crate::contract::UiView;
use crate::error::CogxError;
use crate::runtime::state::CoreRuntime;
use crate::ui::find_ui;
use crate::ui::read_ui_readme;
use crate::ui::scan_uis;
use crate::ui::validate_ui_directory;
use crate::workspace::read_workspace_meta;
use crate::workspace::write_workspace_meta;

impl CoreRuntime {
    /// 列出 UI 资源：内置与全局 UI，按 UI 标识升序；不标记启用项（由前端对比 settings.ui）。
    pub fn list_uis(&self) -> Vec<UiView> {
        let mut views: Vec<UiView> = scan_uis(&self.built_in_ui_root(), &self.global_ui_root())
            .iter()
            .map(|ui| ui.to_view())
            .collect();
        views.sort_by(|left, right| left.ui_id.cmp(&right.ui_id));
        views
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
            "interface.select",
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

    // 重置为内置默认 UI 并清空所有主题选择。
    fn reset_ui_to_default(&self) -> anyhow::Result<()> {
        self.settings.switch_ui(DEFAULT_UI_ID)?;
        self.clear_all_themes()?;
        self.logger.log_system(
            "warn",
            None,
            None,
            "interface.select",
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
