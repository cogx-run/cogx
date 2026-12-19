//! 进程内存指标：读取 CogX 自身进程占用，供控制中心展示（不落盘）。

use std::process::Command;

/// 读取当前 CogX 进程常驻内存字节数；平台或命令不可用时返回 None，不编造数字。
pub fn current_process_memory_bytes() -> Option<u64> {
    platform_process_memory_bytes()
}

#[cfg(target_os = "macos")]
fn platform_process_memory_bytes() -> Option<u64> {
    let pid = std::process::id();
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    parse_kib_to_bytes(text.trim())
}

#[cfg(target_os = "linux")]
fn platform_process_memory_bytes() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let value = rest.trim().trim_end_matches("kB").trim();
            let kib = value.parse::<u64>().ok()?;
            return Some(kib.saturating_mul(1024));
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn platform_process_memory_bytes() -> Option<u64> {
    let pid = std::process::id();
    let script = format!("(Get-Process -Id {pid}).WorkingSet64");
    let output = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    text.trim().parse::<u64>().ok()
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn platform_process_memory_bytes() -> Option<u64> {
    None
}

// 把 KiB 文本换算成字节；空文本、非法数字或 0（受隔离环境限制）返回 None。
#[cfg(target_os = "macos")]
fn parse_kib_to_bytes(text: &str) -> Option<u64> {
    if text.is_empty() {
        return None;
    }
    let kib = text.parse::<u64>().ok()?;
    if kib == 0 {
        return None;
    }
    Some(kib.saturating_mul(1024))
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::current_process_memory_bytes;

    // 覆盖：当前进程内存读取返回合法正数或 None，不 panic。
    #[test]
    fn reads_current_process_memory_safely() {
        if let Some(bytes) = current_process_memory_bytes() {
            assert!(bytes > 0);
        }
    }

    // 覆盖：从 macOS 系统工具输出解析 KiB 数值，非法输入返回 None。
    #[cfg(target_os = "macos")]
    #[test]
    fn parses_kib_text() -> anyhow::Result<()> {
        use super::parse_kib_to_bytes;
        assert_eq!(parse_kib_to_bytes("1024"), Some(1_048_576));
        assert_eq!(parse_kib_to_bytes("0"), None);
        assert_eq!(parse_kib_to_bytes(""), None);
        assert_eq!(parse_kib_to_bytes("abc"), None);
        Ok(())
    }
}
