//! 主题时间表：配置持久化、主题可用性校验与到点切换。
//!
//! 时间文本校验与区间匹配由 `theme::schedule` 纯函数完成；这里只负责读写设置文件、
//! 校验主题可见性与 UI 兼容性、写日志并复用 `select_theme` 完成切换与广播。

use std::path::PathBuf;

use crate::contract::ThemeScheduleConfig;
use crate::contract::WorkspaceId;
use crate::runtime::state::CoreRuntime;
use crate::theme::normalize_theme_schedule;
use crate::theme::scheduled_theme_for_minute;
use crate::theme::validate_theme_schedule;
use crate::time::now_unix_ms;
use crate::workspace::read_workspace_meta;
use crate::workspace::write_workspace_meta;

impl CoreRuntime {
    /// 读取控制中心或工作区的主题时间表。
    pub fn get_theme_schedule(
        &self,
        workspace_id: Option<&WorkspaceId>,
    ) -> anyhow::Result<ThemeScheduleConfig> {
        match workspace_id {
            Some(id) => {
                let record = {
                    let registry = self.workspace.registry();
                    registry.record_or_not_found(id)?
                };
                let root = PathBuf::from(&record.path);
                Ok(read_workspace_meta(&root).preferences.theme_schedule)
            }
            None => Ok(self.settings.get().theme_schedule),
        }
    }

    /// 设置控制中心或工作区的主题时间表；先规范化与校验，再落盘并立即套用一次。
    pub fn set_theme_schedule(
        &self,
        workspace_id: Option<&WorkspaceId>,
        schedule: ThemeScheduleConfig,
    ) -> anyhow::Result<ThemeScheduleConfig> {
        let normalized = normalize_theme_schedule(&schedule);
        validate_theme_schedule(&normalized)?;
        self.ensure_schedule_themes_usable(workspace_id, &normalized)?;
        match workspace_id {
            Some(id) => {
                let record = {
                    let registry = self.workspace.registry();
                    registry.record_or_not_found(id)?
                };
                let root = PathBuf::from(&record.path);
                let mut meta = read_workspace_meta(&root);
                meta.preferences.theme_schedule = normalized.clone();
                write_workspace_meta(&root, &meta)?;
                self.logger.log_system(
                    "info",
                    Some(id),
                    None,
                    "theme.schedule",
                    "UPDATED",
                    Some(format_schedule_summary(&normalized).as_str()),
                );
            }
            None => {
                self.settings.set_theme_schedule(normalized.clone())?;
                self.logger.log_system(
                    "info",
                    None,
                    None,
                    "theme.schedule",
                    "UPDATED",
                    Some(format_schedule_summary(&normalized).as_str()),
                );
            }
        }
        // 保存后立刻按当前时间套用一次，避免等到下一个整分钟才生效。
        self.apply_theme_schedules(now_unix_ms());
        Ok(normalized)
    }

    /// 按当前时间应用控制中心与全部工作区的时间表；到点且主题变化时切换主题。
    pub fn apply_theme_schedules(&self, now_ms: i64) {
        let minute = self.clock.local_minute_of_day(now_ms);
        let control_schedule = self.settings.get().theme_schedule;
        self.apply_schedule_for_scope(None, &control_schedule, minute, now_ms);
        let records = {
            let registry = self.workspace.registry();
            registry.records().to_vec()
        };
        for record in records {
            let root = PathBuf::from(&record.path);
            let meta = read_workspace_meta(&root);
            self.apply_schedule_for_scope(
                Some(&record.workspace_id),
                &meta.preferences.theme_schedule,
                minute,
                now_ms,
            );
        }
    }

    // 对比命中规则的目标主题与当前主题，不同才切换；失败只记日志不打断其它作用域。
    fn apply_schedule_for_scope(
        &self,
        workspace_id: Option<&WorkspaceId>,
        schedule: &ThemeScheduleConfig,
        minute: u16,
        now_ms: i64,
    ) {
        let Some(theme) = scheduled_theme_for_minute(schedule, minute) else {
            return;
        };
        let current = match workspace_id {
            Some(id) => {
                let Ok(record) = self.workspace.registry().record_or_not_found(id) else {
                    return;
                };
                read_workspace_meta(&PathBuf::from(&record.path))
                    .preferences
                    .theme
            }
            None => self.settings.get().theme,
        };
        if theme == current {
            return;
        }
        if let Err(error) = self.select_theme(workspace_id, theme) {
            self.logger.log_system(
                "warn",
                workspace_id,
                None,
                "theme.schedule",
                "APPLY_FAILED",
                Some(format!("theme={theme} at={now_ms}: {error}").as_str()),
            );
        }
    }

    // 校验时间表引用的主题存在且与当前 UI 兼容；空主题表示清空，不校验。
    fn ensure_schedule_themes_usable(
        &self,
        workspace_id: Option<&WorkspaceId>,
        schedule: &ThemeScheduleConfig,
    ) -> anyhow::Result<()> {
        for rule in &schedule.rules {
            let theme_id = rule.theme.trim();
            if theme_id.is_empty() {
                continue;
            }
            let theme = self.find_visible_theme(workspace_id, theme_id)?;
            self.ensure_theme_ui_compatible(&theme)?;
        }
        Ok(())
    }
}

// 生成写入日志的时间表摘要，避免把整段规则 JSON 落进日志。
fn format_schedule_summary(schedule: &ThemeScheduleConfig) -> String {
    format!(
        "enabled={} rules={}",
        schedule.enabled,
        schedule.rules.len()
    )
}
