//! 连续时钟：把系统休眠时间也算进去的计时基准，供 `every`/`after` 使用。
//!
//! 优先使用各平台的连续时钟（Windows GetTickCount64、macOS mach_continuous_time、Linux CLOCK_BOOTTIME）；
//! 其它平台回退到 `Instant` 与 `SystemTime` 差值取较大者的零 FFI 方案。

use std::time::Instant;
use std::time::SystemTime;

/// 返回连续时钟毫秒值；只用于计算时间差，绝对值没有业务含义。
pub fn continuous_now_ms() -> u64 {
    if let Some(nanos) = platform_now_nanos() {
        return u64::try_from(nanos / 1_000_000).unwrap_or(u64::MAX);
    }
    fallback_now_ms()
}

// 零 FFI 回退：单调时钟与墙上时钟各取一个差值，取较大者近似包含休眠时长。
fn fallback_now_ms() -> u64 {
    use std::sync::OnceLock;

    struct FallbackClock {
        origin: Instant,
        wall_origin: SystemTime,
    }
    static CLOCK: OnceLock<FallbackClock> = OnceLock::new();
    let clock = CLOCK.get_or_init(|| FallbackClock {
        origin: Instant::now(),
        wall_origin: SystemTime::now(),
    });
    let monotonic = u64::try_from(clock.origin.elapsed().as_millis()).unwrap_or(u64::MAX);
    let wall = match SystemTime::now().duration_since(clock.wall_origin) {
        Ok(duration) => u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
        Err(_) => monotonic,
    };
    monotonic.max(wall)
}

#[cfg(target_os = "macos")]
fn platform_now_nanos() -> Option<u128> {
    use std::sync::OnceLock;

    #[repr(C)]
    struct MachTimebaseInfo {
        numer: u32,
        denom: u32,
    }

    unsafe extern "C" {
        fn mach_continuous_time() -> u64;
        fn mach_timebase_info(info: *mut MachTimebaseInfo) -> i32;
    }

    static TIMEBASE: OnceLock<Option<(u64, u64)>> = OnceLock::new();
    let timebase = TIMEBASE.get_or_init(|| {
        let mut info = MachTimebaseInfo { numer: 0, denom: 0 };
        // SAFETY: 传入合法栈指针，返回 0 表示成功。
        let status = unsafe { mach_timebase_info(&mut info) };
        if status != 0 || info.denom == 0 {
            return None;
        }
        Some((u64::from(info.numer), u64::from(info.denom)))
    });
    let (numer, denom) = (*timebase)?;
    // SAFETY: mach_continuous_time 无参数、线程安全。
    let ticks = unsafe { mach_continuous_time() };
    Some(u128::from(ticks) * u128::from(numer) / u128::from(denom))
}

#[cfg(target_os = "windows")]
fn platform_now_nanos() -> Option<u128> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTickCount64() -> u64;
    }
    // SAFETY: GetTickCount64 无参数、线程安全。
    let millis = unsafe { GetTickCount64() };
    Some(u128::from(millis) * 1_000_000)
}

#[cfg(target_os = "linux")]
fn platform_now_nanos() -> Option<u128> {
    #[repr(C)]
    struct Timespec {
        tv_sec: i64,
        tv_nsec: i64,
    }

    const CLOCK_BOOTTIME: i32 = 7;

    unsafe extern "C" {
        fn clock_gettime(clk_id: i32, tp: *mut Timespec) -> i32;
    }

    let mut value = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: 传入合法栈指针；CLOCK_BOOTTIME 在 Linux 上包含休眠时间。
    let status = unsafe { clock_gettime(CLOCK_BOOTTIME, &mut value) };
    if status != 0 || value.tv_sec < 0 || value.tv_nsec < 0 {
        return None;
    }
    let seconds = u128::from(value.tv_sec as u64);
    let nanos = u128::from(value.tv_nsec as u64);
    Some(seconds * 1_000_000_000 + nanos)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn platform_now_nanos() -> Option<u128> {
    None
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::continuous_now_ms;

    // 覆盖：连续时钟返回非负毫秒值，且连续两次读数不会倒退。
    #[test]
    fn reads_monotonic_continuous_milliseconds() {
        let first = continuous_now_ms();
        let second = continuous_now_ms();
        assert!(first > 0);
        assert!(second >= first);
    }
}

/// 返回指定墙上时刻在本地时区的当日分钟数（0..1440）；平台接口不可用时回退 UTC。
pub fn local_minute_of_day(now_ms: i64) -> u16 {
    #[cfg(unix)]
    {
        if let Some(value) = unix_local_minute_of_day(now_ms) {
            return value;
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(value) = windows_local_minute_of_day() {
            return value;
        }
    }
    cogx_core::time::utc_minute_of_day(now_ms)
}

// Unix 平台调用本地时区转换函数读取时分；缓冲区足够容纳各平台 struct tm。
#[cfg(unix)]
fn unix_local_minute_of_day(now_ms: i64) -> Option<u16> {
    #[repr(C)]
    struct TmPrefix {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
    }

    unsafe extern "C" {
        fn localtime_r(timep: *const i64, result: *mut u64) -> *mut u64;
    }

    let seconds = now_ms.div_euclid(1000);
    let mut buffer = [0u64; 16];
    // SAFETY: 传入合法时间指针与足够大的对齐缓冲区，返回非空指针表示转换成功。
    let result = unsafe { localtime_r(&seconds, buffer.as_mut_ptr()) };
    if result.is_null() {
        return None;
    }
    // SAFETY: struct tm 前三个字段在所有目标 Unix 平台都是三个 int，且 buffer 已对齐。
    let prefix = unsafe { &*(buffer.as_ptr() as *const TmPrefix) };
    if !(0..=23).contains(&prefix.tm_hour) || !(0..=59).contains(&prefix.tm_min) {
        return None;
    }
    Some((prefix.tm_hour as u16) * 60 + (prefix.tm_min as u16))
}

// Windows 平台调用 GetLocalTime 读取当前本地时分。
#[cfg(target_os = "windows")]
fn windows_local_minute_of_day() -> Option<u16> {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(lp_system_time: *mut SystemTime);
    }

    let mut value = SystemTime {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    // SAFETY: 传入合法栈指针，GetLocalTime 不返回错误码。
    unsafe { GetLocalTime(&mut value) };
    if value.hour > 23 || value.minute > 59 {
        return None;
    }
    Some(value.hour * 60 + value.minute)
}

/// 桌面端连续时钟端口：使用平台连续时钟，非支持平台自动回退到零 FFI 方案。
#[derive(Debug, Default, Clone, Copy)]
pub struct PlatformClockPort;

impl cogx_core::runtime::ports::ClockPort for PlatformClockPort {
    fn continuous_now_ms(&self) -> u64 {
        continuous_now_ms()
    }

    fn local_minute_of_day(&self, now_ms: i64) -> u16 {
        local_minute_of_day(now_ms)
    }
}
