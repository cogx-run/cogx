//! 平台能力：系统剪贴板读写，供源码导入与 AI 助手提示词复制使用。
//!
//! Windows 直接调用 Win32 剪贴板 API（文件列表 `CF_HDROP` 与 Unicode 文本 `CF_UNICODETEXT`）；
//! macOS 直接调用 AppKit NSPasteboard；Linux 尽力尝试 wl/xclip/xsel；均不通过脚本包装。

use crate::platform::clipboard::imp::read_content;
use crate::platform::clipboard::imp::write_content;

/// 剪贴板读取结果：文件路径列表与纯文本内容。
#[derive(Debug, Clone, Default)]
pub struct ClipboardContent {
    /// 剪贴板中复制的文件或目录绝对路径。
    pub paths: Vec<String>,
    /// 剪贴板中的文本（HTML 或源码片段）。
    pub text: String,
}

/// 读取系统剪贴板内容。
pub fn read_clipboard() -> anyhow::Result<ClipboardContent> {
    read_content()
}

/// 把纯文本写入系统剪贴板，覆盖当前内容。
pub fn write_clipboard(text: &str) -> anyhow::Result<()> {
    write_content(text)
}

#[cfg(target_os = "windows")]
mod imp {
    use std::time::Duration;

    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::CloseClipboard;
    use windows::Win32::System::DataExchange::EmptyClipboard;
    use windows::Win32::System::DataExchange::GetClipboardData;
    use windows::Win32::System::DataExchange::OpenClipboard;
    use windows::Win32::System::DataExchange::SetClipboardData;
    use windows::Win32::System::Memory::GMEM_MOVEABLE;
    use windows::Win32::System::Memory::GlobalAlloc;
    use windows::Win32::System::Memory::GlobalLock;
    use windows::Win32::System::Memory::GlobalSize;
    use windows::Win32::System::Memory::GlobalUnlock;
    use windows::Win32::System::Ole::CF_HDROP;
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    use windows::Win32::UI::Shell::DragQueryFileW;
    use windows::Win32::UI::Shell::HDROP;

    use super::ClipboardContent;

    /// 打开剪贴板的最大尝试次数：剪贴板常被其他程序短暂占用，重试几次避免偶发失败。
    const OPEN_ATTEMPTS: usize = 5;
    /// 两次打开尝试之间的等待毫秒数。
    const OPEN_RETRY_DELAY_MS: u64 = 10;

    /// 已打开的剪贴板守卫：离开作用域自动关闭，避免错误路径泄漏剪贴板占用。
    struct ClipboardGuard;

    impl ClipboardGuard {
        // 带重试地打开系统剪贴板；全部失败时返回错误说明。
        fn open() -> anyhow::Result<Self> {
            for attempt in 0..OPEN_ATTEMPTS {
                if unsafe { OpenClipboard(None) }.is_ok() {
                    return Ok(Self);
                }
                if attempt + 1 < OPEN_ATTEMPTS {
                    std::thread::sleep(Duration::from_millis(OPEN_RETRY_DELAY_MS));
                }
            }
            Err(anyhow::anyhow!(
                "failed to open system clipboard after {OPEN_ATTEMPTS} attempts"
            ))
        }
    }

    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            let _ = unsafe { CloseClipboard() };
        }
    }

    pub(super) fn read_content() -> anyhow::Result<ClipboardContent> {
        // 读剪贴板沿用宽松语义：打不开或没有目标格式时返回空内容，不向上报错。
        let Ok(_guard) = ClipboardGuard::open() else {
            return Ok(ClipboardContent::default());
        };
        Ok(ClipboardContent {
            paths: read_file_paths(),
            text: read_unicode_text(),
        })
    }

    // 写入 Unicode 文本：先分配并拷贝 UTF-16 数据，再清空剪贴板交给系统接管内存。
    pub(super) fn write_content(text: &str) -> anyhow::Result<()> {
        let wide = utf16_null_terminated(text);
        let byte_len = wide.len() * std::mem::size_of::<u16>();
        let hglobal = unsafe { GlobalAlloc(GMEM_MOVEABLE, byte_len) }
            .map_err(|error| anyhow::anyhow!("failed to allocate clipboard memory: {error}"))?;
        let pointer = unsafe { GlobalLock(hglobal) };
        if pointer.is_null() {
            free_global(hglobal);
            return Err(anyhow::anyhow!("failed to lock clipboard memory"));
        }
        unsafe {
            std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, pointer as *mut u8, byte_len);
        }
        let _ = unsafe { GlobalUnlock(hglobal) };
        let _guard = ClipboardGuard::open()?;
        if let Err(error) = unsafe { EmptyClipboard() } {
            free_global(hglobal);
            return Err(anyhow::anyhow!("failed to clear clipboard: {error}"));
        }
        let written = unsafe { SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(hglobal.0))) };
        if let Err(error) = written {
            free_global(hglobal);
            return Err(anyhow::anyhow!("failed to write clipboard text: {error}"));
        }
        // SetClipboardData 成功后内存归系统所有，由系统在下次清空或退出时释放。
        Ok(())
    }

    // 读取 CF_HDROP 文件列表；剪贴板里没有文件路径格式时返回空列表。
    fn read_file_paths() -> Vec<String> {
        let Ok(handle) = (unsafe { GetClipboardData(CF_HDROP.0 as u32) }) else {
            return Vec::new();
        };
        let hdrop = HDROP(handle.0);
        let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
        let mut paths = Vec::new();
        for index in 0..count {
            let length = unsafe { DragQueryFileW(hdrop, index, None) } as usize;
            if length == 0 {
                continue;
            }
            let mut buffer: Vec<u16> = vec![0; length + 1];
            let written = unsafe { DragQueryFileW(hdrop, index, Some(buffer.as_mut_slice())) };
            let written = written as usize;
            if written == 0 {
                continue;
            }
            buffer.truncate(written);
            paths.push(String::from_utf16_lossy(&buffer));
        }
        paths
    }

    // 读取 CF_UNICODETEXT 纯文本；没有文本格式或读取失败时返回空串。
    fn read_unicode_text() -> String {
        let Ok(handle) = (unsafe { GetClipboardData(CF_UNICODETEXT.0 as u32) }) else {
            return String::new();
        };
        let hglobal = HGLOBAL(handle.0);
        let pointer = unsafe { GlobalLock(hglobal) };
        if pointer.is_null() {
            return String::new();
        }
        let byte_len = unsafe { GlobalSize(hglobal) };
        let unit_count = byte_len / std::mem::size_of::<u16>();
        let slice = unsafe { std::slice::from_raw_parts(pointer as *const u16, unit_count) };
        let end = slice
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(unit_count);
        let text = String::from_utf16_lossy(&slice[..end]);
        let _ = unsafe { GlobalUnlock(hglobal) };
        text
    }

    // 释放 GlobalAlloc 申请的内存；仅在 SetClipboardData 成功交接给系统之前调用。
    fn free_global(hglobal: HGLOBAL) {
        let _ = unsafe { windows::Win32::Foundation::GlobalFree(Some(hglobal)) };
    }

    // 把文本编码成带结尾 0 的 UTF-16 单元序列：Windows 剪贴板文本格式要求。
    fn utf16_null_terminated(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    // ============================================================================
    // 单元测试
    // ============================================================================

    #[cfg(test)]
    mod tests {
        use super::utf16_null_terminated;

        // 覆盖：UTF-16 编码在结尾追加 0，空串只含终止符。
        #[test]
        fn encodes_utf16_with_terminator() {
            assert_eq!(utf16_null_terminated("hi"), vec![104, 105, 0]);
            assert_eq!(utf16_null_terminated(""), vec![0]);
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2_app_kit::NSPasteboard;
    use objc2_app_kit::NSPasteboardTypeString;
    use objc2_foundation::NSString;

    use super::ClipboardContent;

    /// 读取系统剪贴板文本：调用 AppKit NSPasteboard，无文本格式时返回空内容。
    pub(super) fn read_content() -> anyhow::Result<ClipboardContent> {
        let pasteboard = NSPasteboard::generalPasteboard();
        let pasteboard_type = unsafe { NSPasteboardTypeString };
        let text = match pasteboard.stringForType(pasteboard_type) {
            Some(value) => value.to_string(),
            None => String::new(),
        };
        Ok(ClipboardContent {
            paths: Vec::new(),
            text,
        })
    }

    /// 写入纯文本到系统剪贴板：先清空当前内容，再写入 NSString（NSPasteboardTypeString）。
    pub(super) fn write_content(text: &str) -> anyhow::Result<()> {
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.clearContents();
        let value = NSString::from_str(text);
        let written = pasteboard.setString_forType(&value, unsafe { NSPasteboardTypeString });
        if !written {
            return Err(anyhow::anyhow!("failed to write clipboard text"));
        }
        Ok(())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::io::Write;
    use std::process::Command;
    use std::process::Stdio;

    use super::ClipboardContent;

    pub(super) fn read_content() -> anyhow::Result<ClipboardContent> {
        let candidates: [(&str, &[&str]); 2] = [
            ("wl-paste", &["--no-newline"]),
            ("xclip", &["-o", "-selection", "clipboard"]),
        ];
        for (command, args) in candidates {
            let Ok(output) = Command::new(command).args(args).output() else {
                continue;
            };
            if output.status.success() {
                return Ok(ClipboardContent {
                    paths: Vec::new(),
                    text: String::from_utf8_lossy(&output.stdout).into_owned(),
                });
            }
        }
        Ok(ClipboardContent::default())
    }

    pub(super) fn write_content(text: &str) -> anyhow::Result<()> {
        let candidates: [(&str, &[&str]); 3] = [
            ("wl-copy", &[]),
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
        ];
        let mut last_error: Option<String> = None;
        for (command, args) in candidates {
            let spawned = Command::new(command)
                .args(args)
                .stdin(Stdio::piped())
                .spawn();
            let mut child = match spawned {
                Ok(value) => value,
                Err(_) => continue,
            };
            if let Some(mut stdin) = child.stdin.take()
                && let Err(error) = stdin.write_all(text.as_bytes())
            {
                last_error = Some(format!("{command} stdin write failed: {error}"));
                continue;
            }
            match child.wait() {
                Ok(status) if status.success() => return Ok(()),
                Ok(status) => last_error = Some(format!("{command} failed: {status}")),
                Err(error) => last_error = Some(format!("{command} wait failed: {error}")),
            }
        }
        Err(anyhow::anyhow!(
            "no available clipboard writer on this system{}",
            last_error
                .map(|value| format!(": {value}"))
                .unwrap_or_default()
        ))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
mod imp {
    use super::ClipboardContent;

    pub(super) fn read_content() -> anyhow::Result<ClipboardContent> {
        Ok(ClipboardContent::default())
    }

    pub(super) fn write_content(_text: &str) -> anyhow::Result<()> {
        Err(anyhow::anyhow!(
            "clipboard writing is not supported on this platform"
        ))
    }
}
