// 主题时间表运行时单元测试：覆盖持久化、校验与按分钟套用。

use super::create_state;
use crate::contract::ThemeScheduleConfig;
use crate::contract::ThemeScheduleRule;
use crate::time::now_unix_ms;
use crate::time::utc_minute_of_day;
use crate::workspace::read_workspace_meta;
use cogx_fs as fs;
use std::path::Path;

// 组装一条在当前分钟命中的规则，便于确定性地验证到点切换。
fn rule_for_now(now_ms: i64, theme: &str) -> ThemeScheduleRule {
    let minute = utc_minute_of_day(now_ms);
    let end = (minute + 1) % 1440;
    ThemeScheduleRule {
        start: format!("{:02}:{:02}", minute / 60, minute % 60),
        end: format!("{:02}:{:02}", end / 60, end % 60),
        theme: theme.to_string(),
    }
}

// 覆盖：控制中心与工作区时间表分别落盘，保存时规范化并拒绝非法配置。
#[test]
fn persists_global_and_workspace_theme_schedule() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-theme-schedule")?;
    let state = create_state(root.join("logs"))?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(&workspace_dir)?;
    let workspace = state.register_workspace(
        workspace_dir.to_string_lossy().as_ref(),
        Some("demo"),
        false,
    )?;

    let schedule = ThemeScheduleConfig {
        enabled: true,
        rules: vec![ThemeScheduleRule {
            start: " 08:00 ".to_string(),
            end: "18:00".to_string(),
            theme: String::new(),
        }],
    };
    let saved = state.set_theme_schedule(None, schedule)?;
    assert_eq!(saved.rules[0].start, "08:00");
    assert_eq!(state.settings().get().theme_schedule, saved);

    let workspace_schedule = ThemeScheduleConfig {
        enabled: true,
        rules: vec![ThemeScheduleRule {
            start: "22:00".to_string(),
            end: "06:00".to_string(),
            theme: String::new(),
        }],
    };
    let saved_workspace =
        state.set_theme_schedule(Some(&workspace.workspace_id), workspace_schedule.clone())?;
    assert_eq!(saved_workspace, workspace_schedule);
    let meta = read_workspace_meta(Path::new(&workspace.path));
    assert_eq!(meta.preferences.theme_schedule, workspace_schedule);

    let invalid = ThemeScheduleConfig {
        enabled: true,
        rules: vec![ThemeScheduleRule {
            start: "bad".to_string(),
            end: "18:00".to_string(),
            theme: String::new(),
        }],
    };
    assert!(state.set_theme_schedule(None, invalid).is_err());
    assert_eq!(state.settings().get().theme_schedule, saved);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：命中规则时按当前分钟清空已有主题；未启用或无命中时保持原主题。
#[test]
fn applies_matching_schedule_to_control_and_workspace() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-theme-schedule-apply")?;
    let state = create_state(root.join("logs"))?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(&workspace_dir)?;
    let workspace = state.register_workspace(
        workspace_dir.to_string_lossy().as_ref(),
        Some("demo"),
        false,
    )?;

    let now_ms = now_unix_ms();
    state.settings().set_theme("local.stale")?;
    let meta_path = workspace_dir.join(".cogx").join("workspace.json");
    let mut meta = read_workspace_meta(&workspace_dir);
    meta.preferences.theme = "local.stale".to_string();
    crate::workspace::write_workspace_meta(&workspace_dir, &meta)?;
    assert!(meta_path.is_file());

    let schedule = ThemeScheduleConfig {
        enabled: true,
        rules: vec![rule_for_now(now_ms, "")],
    };
    state.set_theme_schedule(None, schedule.clone())?;
    state.set_theme_schedule(Some(&workspace.workspace_id), schedule)?;
    // set_theme_schedule 保存后会立即套用一次，控制中心与工作区主题都应被清空。
    assert_eq!(state.settings().get().theme, "");
    assert_eq!(read_workspace_meta(&workspace_dir).preferences.theme, "");

    state.settings().set_theme("local.stale")?;
    let disabled = ThemeScheduleConfig {
        enabled: false,
        rules: vec![rule_for_now(now_ms, "")],
    };
    let mut meta = read_workspace_meta(&workspace_dir);
    meta.preferences.theme = "local.stale".to_string();
    meta.preferences.theme_schedule = disabled.clone();
    crate::workspace::write_workspace_meta(&workspace_dir, &meta)?;
    state.settings().set_theme_schedule(disabled)?;
    state.apply_theme_schedules(now_ms);
    assert_eq!(state.settings().get().theme, "local.stale");
    assert_eq!(
        read_workspace_meta(&workspace_dir).preferences.theme,
        "local.stale"
    );

    let _ = fs::remove_dir_all(&root);
    Ok(())
}
