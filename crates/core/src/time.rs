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

/// 从启动时间算到当前经过的毫秒数；启动时间在未来时返回 0。
pub fn elapsed_ms_since(started_at: i64) -> u64 {
    let now = now_unix_ms();
    if now <= started_at {
        return 0;
    }
    u64::try_from(now - started_at).unwrap_or_default()
}

#[cfg(test)]
mod tests;
