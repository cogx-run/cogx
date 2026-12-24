use std::time::SystemTime;
use std::time::UNIX_EPOCH;

/// 当前 Unix 毫秒时间戳。
///
/// 时间早于 Unix 纪元时返回 0，超出 i64 范围时饱和到 `i64::MAX`，不影响业务。
pub fn now_unix_ms() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_millis()).unwrap_or(i64::MAX),
        Err(_) => 0,
    }
}

/// 把 Unix 毫秒换算成 UTC 当日分钟数（0..1440）；平台无本地时区能力时作为回退。
pub fn utc_minute_of_day(now_ms: i64) -> u16 {
    let total_minutes = now_ms.div_euclid(60_000);
    let minute = total_minutes.rem_euclid(1440);
    minute as u16
}

/// 从启动时间算到当前经过的毫秒数；启动时间在未来时返回 0。
pub fn elapsed_ms_since(started_at: i64) -> u64 {
    let now = now_unix_ms();
    if now <= started_at {
        return 0;
    }
    u64::try_from(now - started_at).unwrap_or_default()
}

/// 把系统时间转成 UTC 日期与 ISO 时间戳，避免额外引入时间库。
///
/// 返回 `(YYYY-MM-DD, YYYY-MM-DDTHH:MM:SS.mmmZ)`，日志按日期分卷与展示共用。
pub fn format_timestamp(time: SystemTime) -> (String, String) {
    let duration = match time.duration_since(UNIX_EPOCH) {
        Ok(value) => value,
        Err(_) => {
            return (
                "1970-01-01".to_string(),
                "1970-01-01T00:00:00.000Z".to_string(),
            );
        }
    };
    let total_seconds = duration.as_secs();
    let seconds = i64::try_from(total_seconds).unwrap_or_default();
    let millis = duration.subsec_millis();
    let days = seconds.div_euclid(86_400);
    let remaining = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = remaining / 3600;
    let minute = (remaining % 3600) / 60;
    let second = remaining % 60;
    let date = format!("{year:04}-{month:02}-{day:02}");
    let timestamp = format!("{date}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z");
    (date, timestamp)
}

/// 从 1970-01-01 起的天数换算公历日期（Howard Hinnant 算法）。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted / 146_097
    } else {
        (shifted - 146_096) / 146_097
    };
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let final_year = if month <= 2 { year + 1 } else { year };
    (final_year, month as u32, day as u32)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
