//! 进程内存指标：读取 CogX 自身进程占用与进程树内存，供控制中心展示（不落盘）。

/// 读取当前 CogX 进程常驻内存字节数；平台或系统调用不可用时返回 None，不编造数字。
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

/// 按父进程关系收集进程树（含根进程），用于汇总 CogX 及其子进程内存。
#[cfg(any(target_os = "windows", test))]
fn collect_process_tree(entries: &[(u32, u32)], root: u32) -> Vec<u32> {
    let mut ids = vec![root];
    let mut index = 0usize;
    while index < ids.len() {
        let parent = ids[index];
        index += 1;
        for (pid, parent_pid) in entries {
            if *parent_pid == parent && !ids.contains(pid) {
                ids.push(*pid);
            }
        }
    }
    ids
}

#[cfg(target_os = "windows")]
fn platform_process_tree_memory_bytes() -> Option<u64> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::CreateToolhelp32Snapshot;
    use windows::Win32::System::Diagnostics::ToolHelp::PROCESSENTRY32W;
    use windows::Win32::System::Diagnostics::ToolHelp::Process32FirstW;
    use windows::Win32::System::Diagnostics::ToolHelp::Process32NextW;
    use windows::Win32::System::Diagnostics::ToolHelp::TH32CS_SNAPPROCESS;

    // 微软文档：CreateToolhelp32Snapshot + Process32FirstW/NextW 枚举系统进程的父子关系。
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
    let mut entries: Vec<(u32, u32)> = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut next = unsafe { Process32FirstW(snapshot, &mut entry) };
    while next.is_ok() {
        entries.push((entry.th32ProcessID, entry.th32ParentProcessID));
        next = unsafe { Process32NextW(snapshot, &mut entry) };
    }
    let _ = unsafe { CloseHandle(snapshot) };
    let current_pid = std::process::id();
    let tree = collect_process_tree(&entries, current_pid);
    let mut total: u64 = 0;
    for pid in tree {
        let bytes = if pid == current_pid {
            process_working_set_current()
        } else {
            process_working_set_remote(pid)
        };
        if let Some(value) = bytes {
            total = total.saturating_add(value);
        }
    }
    if total == 0 { None } else { Some(total) }
}

#[cfg(not(target_os = "windows"))]
fn platform_process_tree_memory_bytes() -> Option<u64> {
    None
}

// 读取当前进程工作集大小（字节）：GetCurrentProcess 返回伪句柄，无需打开或关闭。
#[cfg(target_os = "windows")]
fn process_working_set_current() -> Option<u64> {
    use windows::Win32::System::ProcessStatus::GetProcessMemoryInfo;
    use windows::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS;
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let result = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    if result.is_err() {
        return None;
    }
    working_set_value(counters.WorkingSetSize)
}

// 读取指定进程工作集大小（字节）；打开进程失败（权限不足或已退出）返回 None。
#[cfg(target_os = "windows")]
fn process_working_set_remote(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::GetProcessMemoryInfo;
    use windows::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS;
    use windows::Win32::System::Threading::OpenProcess;
    use windows::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;
    use windows::Win32::System::Threading::PROCESS_VM_READ;

    let process = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
            false,
            pid,
        )
    }
    .ok()?;
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let result = unsafe { GetProcessMemoryInfo(process, &mut counters, size) };
    let _ = unsafe { CloseHandle(process) };
    if result.is_err() {
        return None;
    }
    working_set_value(counters.WorkingSetSize)
}

// 工作集字节数归一到 Option：0 视为读取无效。
#[cfg(target_os = "windows")]
fn working_set_value(bytes: usize) -> Option<u64> {
    if bytes == 0 { None } else { Some(bytes as u64) }
}

#[cfg(target_os = "macos")]
fn platform_process_memory_bytes() -> Option<u64> {
    // Apple libproc：proc_pid_rusage 读取进程资源用量，RUSAGE_INFO_V2 的 ri_resident_size 即常驻内存字节数。
    let pid = std::process::id() as libc::c_int;
    let mut info = std::mem::MaybeUninit::<libc::rusage_info_v2>::zeroed();
    let result = unsafe {
        libc::proc_pid_rusage(
            pid,
            libc::RUSAGE_INFO_V2,
            info.as_mut_ptr() as *mut libc::rusage_info_t,
        )
    };
    if result != 0 {
        return None;
    }
    let info = unsafe { info.assume_init() };
    let bytes = info.ri_resident_size;
    if bytes == 0 { None } else { Some(bytes) }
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
    process_working_set_current()
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn platform_process_memory_bytes() -> Option<u64> {
    None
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
    use super::collect_process_tree;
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

    // 覆盖：进程树按父子关系收集根进程与全部后代，不包含无关进程。
    #[test]
    fn collects_process_tree_descendants() {
        let entries = [(10u32, 1u32), (11, 10), (12, 11), (20, 1)];
        let tree = collect_process_tree(&entries, 10);
        assert!(tree.contains(&10));
        assert!(tree.contains(&11));
        assert!(tree.contains(&12));
        assert!(!tree.contains(&20));
    }

    // 覆盖：当前进程内存读取返回合法正数或 None，不 panic。
    #[test]
    fn reads_current_process_memory_safely() {
        if let Some(bytes) = current_process_memory_bytes() {
            assert!(bytes > 0);
        }
    }

    // 覆盖：Windows 进程树内存读数包含当前进程且为正数；其他平台返回 None。
    #[cfg(target_os = "windows")]
    #[test]
    fn reads_process_tree_memory_on_windows() {
        if let Some(bytes) = super::process_tree_memory_bytes() {
            assert!(bytes > 0);
        }
    }
}
