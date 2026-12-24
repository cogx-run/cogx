//! 主题时间表纯规则：时间文本解析、配置校验与当前分钟命中判断。
//!
//! 只做时间计算，不依赖线程、文件或平台时钟；调度与持久化由运行时负责。

use crate::contract::ThemeScheduleConfig;
use crate::contract::ThemeScheduleRule;
use crate::error::CogxError;

use super::scan::validate_theme_id;

/// 校验时间表配置：时间格式必须是 `HH:MM`，起止不能相同，主题标识格式合法。
pub fn validate_theme_schedule(schedule: &ThemeScheduleConfig) -> anyhow::Result<()> {
    for (index, rule) in schedule.rules.iter().enumerate() {
        let start = parse_time_text(&rule.start).ok_or_else(|| {
            CogxError::invalid_argument(format!(
                "theme schedule rule {index} has invalid start time: {}",
                rule.start
            ))
        })?;
        let end = parse_time_text(&rule.end).ok_or_else(|| {
            CogxError::invalid_argument(format!(
                "theme schedule rule {index} has invalid end time: {}",
                rule.end
            ))
        })?;
        if start == end {
            return Err(CogxError::invalid_argument(format!(
                "theme schedule rule {index} start and end must differ"
            ))
            .into());
        }
        let theme = rule.theme.trim();
        if !theme.is_empty() {
            validate_theme_id(theme)?;
        }
    }
    Ok(())
}

/// 规范化时间表配置：只去除时间与主题标识两端空白，不改变规则顺序。
pub fn normalize_theme_schedule(schedule: &ThemeScheduleConfig) -> ThemeScheduleConfig {
    let mut rules: Vec<ThemeScheduleRule> = Vec::new();
    for rule in &schedule.rules {
        rules.push(ThemeScheduleRule {
            start: rule.start.trim().to_string(),
            end: rule.end.trim().to_string(),
            theme: rule.theme.trim().to_string(),
        });
    }
    ThemeScheduleConfig {
        enabled: schedule.enabled,
        rules,
    }
}

/// 解析 `HH:MM` 文本为当日分钟数；格式不合法返回 None。
pub fn parse_time_text(text: &str) -> Option<u16> {
    let trimmed = text.trim();
    if trimmed.len() != 5 {
        return None;
    }
    let bytes = trimmed.as_bytes();
    if bytes[2] != b':' {
        return None;
    }
    if !bytes[..2].iter().all(u8::is_ascii_digit) || !bytes[3..].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let hour = u16::from(bytes[0] - b'0') * 10 + u16::from(bytes[1] - b'0');
    let minute = u16::from(bytes[3] - b'0') * 10 + u16::from(bytes[4] - b'0');
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(hour * 60 + minute)
}

/// 判断分钟是否落在 `[start, end)` 区间；`start > end` 表示跨午夜，`start == end` 恒不命中。
pub fn minute_in_schedule_range(minute: u16, start: u16, end: u16) -> bool {
    if start == end {
        return false;
    }
    if start < end {
        minute >= start && minute < end
    } else {
        minute >= start || minute < end
    }
}

/// 在时间表中查找当前分钟命中的第一条规则；未启用或无命中返回 None。
pub fn scheduled_theme_for_minute(schedule: &ThemeScheduleConfig, minute: u16) -> Option<&str> {
    if !schedule.enabled {
        return None;
    }
    for rule in &schedule.rules {
        let Some(start) = parse_time_text(&rule.start) else {
            continue;
        };
        let Some(end) = parse_time_text(&rule.end) else {
            continue;
        };
        if minute_in_schedule_range(minute, start, end) {
            return Some(rule.theme.trim());
        }
    }
    None
}

/// 从时间表里移除引用指定主题的规则；返回是否有改动。
pub fn remove_theme_from_schedule(schedule: &mut ThemeScheduleConfig, theme_id: &str) -> bool {
    let before = schedule.rules.len();
    schedule.rules.retain(|rule| rule.theme.trim() != theme_id);
    schedule.rules.len() != before
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::minute_in_schedule_range;
    use super::normalize_theme_schedule;
    use super::parse_time_text;
    use super::remove_theme_from_schedule;
    use super::scheduled_theme_for_minute;
    use super::validate_theme_schedule;
    use crate::contract::ThemeScheduleConfig;
    use crate::contract::ThemeScheduleRule;

    // 覆盖：时间文本严格按 HH:MM 解析，越界与非法格式返回 None。
    #[test]
    fn parses_time_text_strictly() {
        assert_eq!(parse_time_text("00:00"), Some(0));
        assert_eq!(parse_time_text("08:30"), Some(510));
        assert_eq!(parse_time_text("23:59"), Some(1439));
        assert_eq!(parse_time_text("24:00"), None);
        assert_eq!(parse_time_text("8:30"), None);
        assert_eq!(parse_time_text("08:60"), None);
        assert_eq!(parse_time_text("08-30"), None);
        assert_eq!(parse_time_text(""), None);
    }

    // 覆盖：普通区间含起点不含终点，跨午夜区间覆盖两端。
    #[test]
    fn matches_ranges_including_midnight_crossing() {
        assert!(minute_in_schedule_range(480, 480, 1080));
        assert!(!minute_in_schedule_range(1080, 480, 1080));
        assert!(!minute_in_schedule_range(479, 480, 1080));
        assert!(minute_in_schedule_range(1380, 1320, 360));
        assert!(minute_in_schedule_range(60, 1320, 360));
        assert!(!minute_in_schedule_range(720, 1320, 360));
        assert!(!minute_in_schedule_range(480, 480, 480));
    }

    // 覆盖：校验拒绝非法时间、起止相同与非法主题标识；规范化去除两端空白。
    #[test]
    fn validates_and_normalizes_schedule() -> anyhow::Result<()> {
        let valid = ThemeScheduleConfig {
            enabled: true,
            rules: vec![ThemeScheduleRule {
                start: " 08:00 ".to_string(),
                end: "18:00".to_string(),
                theme: " built-in.origin-sujianbai ".to_string(),
            }],
        };
        let normalized = normalize_theme_schedule(&valid);
        assert_eq!(normalized.rules[0].start, "08:00");
        assert_eq!(normalized.rules[0].theme, "built-in.origin-sujianbai");
        validate_theme_schedule(&normalized)?;

        let bad_time = ThemeScheduleConfig {
            enabled: true,
            rules: vec![ThemeScheduleRule {
                start: "25:00".to_string(),
                end: "18:00".to_string(),
                theme: String::new(),
            }],
        };
        assert!(validate_theme_schedule(&bad_time).is_err());

        let same_time = ThemeScheduleConfig {
            enabled: true,
            rules: vec![ThemeScheduleRule {
                start: "08:00".to_string(),
                end: "08:00".to_string(),
                theme: String::new(),
            }],
        };
        assert!(validate_theme_schedule(&same_time).is_err());

        let bad_theme = ThemeScheduleConfig {
            enabled: true,
            rules: vec![ThemeScheduleRule {
                start: "08:00".to_string(),
                end: "18:00".to_string(),
                theme: "Bad_Id".to_string(),
            }],
        };
        assert!(validate_theme_schedule(&bad_theme).is_err());
        Ok(())
    }

    // 覆盖：禁用时不命中，启用时返回第一条命中规则的主题，空主题表示清空。
    #[test]
    fn resolves_first_matching_rule() {
        let rules = vec![
            ThemeScheduleRule {
                start: "08:00".to_string(),
                end: "18:00".to_string(),
                theme: "local.day".to_string(),
            },
            ThemeScheduleRule {
                start: "18:00".to_string(),
                end: "08:00".to_string(),
                theme: String::new(),
            },
        ];
        let disabled = ThemeScheduleConfig {
            enabled: false,
            rules: rules.clone(),
        };
        assert_eq!(scheduled_theme_for_minute(&disabled, 600), None);

        let enabled = ThemeScheduleConfig {
            enabled: true,
            rules,
        };
        assert_eq!(scheduled_theme_for_minute(&enabled, 600), Some("local.day"));
        assert_eq!(scheduled_theme_for_minute(&enabled, 1200), Some(""));
        assert_eq!(scheduled_theme_for_minute(&enabled, 1080), Some(""));
    }

    // 覆盖：删除主题时移除引用它的规则并报告改动。
    #[test]
    fn removes_rules_referencing_theme() {
        let mut schedule = ThemeScheduleConfig {
            enabled: true,
            rules: vec![
                ThemeScheduleRule {
                    start: "08:00".to_string(),
                    end: "18:00".to_string(),
                    theme: "local.a".to_string(),
                },
                ThemeScheduleRule {
                    start: "18:00".to_string(),
                    end: "08:00".to_string(),
                    theme: "local.b".to_string(),
                },
            ],
        };
        assert!(remove_theme_from_schedule(&mut schedule, "local.a"));
        assert_eq!(schedule.rules.len(), 1);
        assert_eq!(schedule.rules[0].theme, "local.b");
        assert!(!remove_theme_from_schedule(&mut schedule, "local.missing"));
    }
}
