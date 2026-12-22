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

/// 桌面端连续时钟端口：使用平台连续时钟，非支持平台自动回退到零 FFI 方案。
#[derive(Debug, Default, Clone, Copy)]
pub struct PlatformClockPort;

impl cogx_core::runtime::ports::ClockPort for PlatformClockPort {
    fn continuous_now_ms(&self) -> u64 {
        continuous_now_ms()
    }
}
