//! Windows 平台公共支撑：线程 COM 初始化守卫与宽字符串转换。

use std::ffi::c_void;

use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;
use windows::Win32::System::Com::CoInitializeEx;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::CoUninitialize;
use windows::core::PWSTR;

/// COM 初始化守卫：在当前线程按 STA 模式初始化 COM，离开作用域自动反初始化。
///
/// Shell 官方 API（IShellLinkW、IShellItemImageFactory、IApplicationActivationManager 等）
/// 要求调用线程已初始化 COM；微软文档推荐桌面程序使用 STA（COINIT_APARTMENTTHREADED）。
pub(crate) struct ComGuard {
    should_uninitialize: bool,
}

impl ComGuard {
    /// 初始化当前线程的 COM；线程已被其它模式初始化时复用现有套间且不重复反初始化。
    pub(crate) fn new() -> anyhow::Result<Self> {
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if result.is_ok() {
            return Ok(Self {
                should_uninitialize: true,
            });
        }
        // RPC_E_CHANGED_MODE：当前线程已用其它套间模式初始化过，COM 仍可用，只是不能配对反初始化。
        if result == RPC_E_CHANGED_MODE {
            return Ok(Self {
                should_uninitialize: false,
            });
        }
        Err(anyhow::anyhow!("failed to initialize COM: {result:?}"))
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninitialize {
            unsafe { CoUninitialize() };
        }
    }
}

/// 把 Rust 字符串编码成带结尾 0 的 UTF-16 单元序列，供 Win32 宽字符 API 使用。
pub(crate) fn wide_null_terminated(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 读取固定宽度缓冲区里的 UTF-16 文本：截断到第一个 0，忽略后续残留内容。
pub(crate) fn wide_buffer_to_string(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// 接管 Shell 返回的 CoTaskMemAlloc 宽字符串：读取文本后按官方要求用 CoTaskMemFree 释放。
pub(crate) fn take_pwstr(pointer: PWSTR) -> String {
    if pointer.0.is_null() {
        return String::new();
    }
    let mut length = 0usize;
    loop {
        let unit = unsafe { *pointer.0.add(length) };
        if unit == 0 {
            break;
        }
        length += 1;
    }
    let slice = unsafe { std::slice::from_raw_parts(pointer.0, length) };
    let text = String::from_utf16_lossy(slice);
    unsafe { CoTaskMemFree(Some(pointer.0 as *const c_void)) };
    text
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::wide_buffer_to_string;
    use super::wide_null_terminated;

    // 覆盖：宽字符编码在结尾追加 0，缓冲区读取截断到第一个 0。
    #[test]
    fn encodes_and_reads_wide_strings() {
        assert_eq!(wide_null_terminated("hi"), vec![104, 105, 0]);
        assert_eq!(wide_null_terminated(""), vec![0]);
        let buffer = [104u16, 105, 0, 120];
        assert_eq!(wide_buffer_to_string(&buffer), "hi");
        assert_eq!(wide_buffer_to_string(&[]), "");
    }
}
