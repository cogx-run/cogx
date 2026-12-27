//! 进程内存指标：读取 CogX 自身进程占用与进程树内存，供控制中心展示（不落盘）。

use std::process::Command;

/// 读取当前 CogX 进程常驻内存字节数；平台或命令不可用时返回 None，不编造数字。
pub fn current_process_memory_bytes() -> Option<u64> {
    platform_process_memory_bytes()
}

/// 平台是否支持按实例估算插件内存；当前仅 Windows 通过进程树增量粗估。
pub fn plugin_memory_supported() -> bool {
    cfg!(target_os = "windows")
}

/// 读取当前 CogX 进程树的常驻内存字节数；仅 Windows 支持，其他平台返回 None。
pub fn process_tree_memory_bytes() -> Option<u64> {
    platform_process_tree_memory_bytes()
}

/// 计算启动前后进程树内存增量；任一缺失、非法或非正增量返回 None。
pub fn memory_delta(before: Option<u64>, after: Option<u64>) -> Option<u64> {
    let before = before?;
    let after = after?;
    if after <= before {
        return None;
    }
    Some(after - before)
}

#[cfg(target_os = "windows")]
fn platform_process_tree_memory_bytes() -> Option<u64> {
    let pid = std::process::id();
    let script = format!(
        "$root = {pid}; $procs = Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,WorkingSetSize; $ids = New-Object System.Collections.Generic.HashSet[int]; [void]$ids.Add($root); $changed = $true; while ($changed) {{ $changed = $false; foreach ($p in $procs) {{ if ($ids.Contains([int]$p.ParentProcessId) -and -not $ids.Contains([int]$p.ProcessId)) {{ [void]$ids.Add([int]$p.ProcessId); $changed = $true }} }} }}; $sum = 0; foreach ($p in $procs) {{ if ($ids.Contains([int]$p.ProcessId)) {{ $sum += [int64]$p.WorkingSetSize }} }}; Write-Output $sum"
    );
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    super::process::hide_console_window(&mut command);
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    parse_positive_u64(text.trim())
}

#[cfg(not(target_os = "windows"))]
fn platform_process_tree_memory_bytes() -> Option<u64> {
    None
}

// 解析正整数内存文本；空串、非法或 0 返回 None。
#[cfg(any(target_os = "windows", test))]
fn parse_positive_u64(text: &str) -> Option<u64> {
    let value = text.trim().parse::<u64>().ok()?;
    if value == 0 {
        return None;
    }
    Some(value)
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
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-Command", &script]);
    super::process::hide_console_window(&mut command);
    let output = command.output().ok()?;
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

/// 桌面端指标端口：包装平台进程内存读数。
#[derive(Debug, Default, Clone, Copy)]
pub struct PlatformMetricsPort;

impl cogx_core::runtime::ports::MetricsPort for PlatformMetricsPort {
    fn plugin_memory_supported(&self) -> bool {
        plugin_memory_supported()
    }

    fn process_tree_memory_bytes(&self) -> Option<u64> {
        process_tree_memory_bytes()
    }

    fn current_process_memory_bytes(&self) -> Option<u64> {
        current_process_memory_bytes()
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::current_process_memory_bytes;
    use super::memory_delta;

    // 覆盖：启动前后内存增量只在后值大于前值时返回差值，其余返回 None。
    #[test]
    fn computes_positive_memory_delta() {
        assert_eq!(memory_delta(Some(100), Some(250)), Some(150));
        assert_eq!(memory_delta(Some(100), Some(100)), None);
        assert_eq!(memory_delta(Some(300), Some(100)), None);
        assert_eq!(memory_delta(None, Some(100)), None);
        assert_eq!(memory_delta(Some(100), None), None);
    }

    // 覆盖：进程树内存文本只接受正整数，空串、0 与非法输入返回 None。
    #[test]
    fn parses_positive_memory_text() {
        use super::parse_positive_u64;
        assert_eq!(parse_positive_u64(" 4096\r\n"), Some(4096));
        assert_eq!(parse_positive_u64("0"), None);
        assert_eq!(parse_positive_u64("abc"), None);
        assert_eq!(parse_positive_u64(""), None);
    }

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
