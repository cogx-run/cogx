//! 平台能力：开机自启读写。业务层只调用 `is_enabled` / `set_enabled`，不关心系统差异。

use cogx_core::CogxError;

/// 读取当前平台的开机自启状态。
pub fn is_enabled() -> anyhow::Result<bool> {
    imp::is_enabled()
}

/// 开启或关闭当前平台的开机自启。
pub fn set_enabled(enabled: bool) -> anyhow::Result<()> {
    imp::set_enabled(enabled)
}

// 读取当前可执行文件路径文本，失败归为内部错误。
fn current_exe_text() -> anyhow::Result<String> {
    let path = std::env::current_exe().map_err(|error| {
        CogxError::internal(format!("failed to resolve current executable: {error}"))
    })?;
    Ok(path.to_string_lossy().to_string())
}

#[cfg(target_os = "macos")]
mod imp {
    use std::fs;
    use std::io::ErrorKind;
    use std::path::PathBuf;

    use cogx_core::CogxError;

    use super::current_exe_text;
    use crate::platform::paths::home_directory;

    const LAUNCH_AGENT_LABEL: &str = "run.cogx.client";

    fn plist_path() -> anyhow::Result<PathBuf> {
        let home = home_directory()
            .ok_or_else(|| CogxError::internal("failed to resolve home directory for autostart"))?;
        Ok(home
            .join("Library")
            .join("LaunchAgents")
            .join(format!("{LAUNCH_AGENT_LABEL}.plist")))
    }

    /// 读取 macOS 开机自启状态：LaunchAgents plist 是否存在。
    pub(super) fn is_enabled() -> anyhow::Result<bool> {
        Ok(plist_path()?.exists())
    }

    /// 写入或删除 macOS 开机自启 LaunchAgents plist。
    pub(super) fn set_enabled(enabled: bool) -> anyhow::Result<()> {
        let path = plist_path()?;
        if !enabled {
            return match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
                Err(error) => Err(CogxError::internal(format!(
                    "failed to remove autostart plist {}: {error}",
                    path.display()
                ))
                .into()),
            };
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                CogxError::internal(format!(
                    "failed to create launch agents directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        let exe = escape_xml(&current_exe_text()?);
        let content = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>{LAUNCH_AGENT_LABEL}</string>\n  <key>ProgramArguments</key>\n  <array>\n    <string>{exe}</string>\n  </array>\n  <key>RunAtLoad</key>\n  <true/>\n</dict>\n</plist>\n"
        );
        fs::write(&path, content).map_err(|error| {
            CogxError::internal(format!(
                "failed to write autostart plist {}: {error}",
                path.display()
            ))
            .into()
        })
    }

    fn escape_xml(raw: &str) -> String {
        raw.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;

    use cogx_core::CogxError;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    use windows::Win32::System::Registry::REG_SZ;
    use windows::Win32::System::Registry::RRF_RT_REG_SZ;
    use windows::Win32::System::Registry::RegDeleteKeyValueW;
    use windows::Win32::System::Registry::RegGetValueW;
    use windows::Win32::System::Registry::RegSetKeyValueW;
    use windows::core::PCWSTR;

    use super::current_exe_text;

    /// HKCU 下相对路径：当前用户登录启动项，与旧实现写入的位置完全一致。
    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    /// 启动项值名；保持 `CogX` 不变，升级后旧设置继续生效。
    const VALUE_NAME: &str = "CogX";

    /// 读取 Windows 开机自启状态：查询 HKCU Run 注册表值是否存在。
    pub(super) fn is_enabled() -> anyhow::Result<bool> {
        let subkey = wide_null_terminated(RUN_SUBKEY);
        let value_name = wide_null_terminated(VALUE_NAME);
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                PCWSTR(value_name.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                None,
                None,
            )
        };
        Ok(status == ERROR_SUCCESS)
    }

    /// 写入或删除 Windows 开机自启注册表值：直接调用注册表 API，不启动外部进程。
    pub(super) fn set_enabled(enabled: bool) -> anyhow::Result<()> {
        let subkey = wide_null_terminated(RUN_SUBKEY);
        let value_name = wide_null_terminated(VALUE_NAME);
        if !enabled {
            // 删除保持幂等：值不存在与成功等价，其它删除失败也不阻断关闭自启。
            let _ = unsafe {
                RegDeleteKeyValueW(
                    HKEY_CURRENT_USER,
                    PCWSTR(subkey.as_ptr()),
                    PCWSTR(value_name.as_ptr()),
                )
            };
            return Ok(());
        }
        let command = format!("\"{}\"", current_exe_text()?);
        let wide_command = wide_null_terminated(&command);
        let byte_len = wide_command.len() * std::mem::size_of::<u16>();
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                PCWSTR(value_name.as_ptr()),
                REG_SZ.0,
                Some(wide_command.as_ptr() as *const c_void),
                byte_len as u32,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(CogxError::internal(format!(
                "failed to write autostart registry value: {status:?}"
            ))
            .into());
        }
        Ok(())
    }

    // 把 Rust 字符串编码成带结尾 0 的 UTF-16 单元序列，供 Win32 宽字符 API 使用。
    fn wide_null_terminated(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    // ============================================================================
    // 单元测试
    // ============================================================================

    #[cfg(test)]
    mod tests {
        use super::wide_null_terminated;

        // 覆盖：宽字符编码在结尾追加 0，空串只含终止符。
        #[test]
        fn encodes_wide_string_with_terminator() {
            assert_eq!(wide_null_terminated("hi"), vec![104, 105, 0]);
            assert_eq!(wide_null_terminated(""), vec![0]);
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::fs;
    use std::io::ErrorKind;
    use std::path::PathBuf;

    use cogx_core::CogxError;

    use super::current_exe_text;
    use crate::platform::paths::home_directory;

    fn desktop_path() -> anyhow::Result<PathBuf> {
        let home = home_directory()
            .ok_or_else(|| CogxError::internal("failed to resolve home directory for autostart"))?;
        Ok(home.join(".config").join("autostart").join("cogx.desktop"))
    }

    /// 读取 Linux 开机自启状态：autostart desktop 文件是否存在。
    pub(super) fn is_enabled() -> anyhow::Result<bool> {
        Ok(desktop_path()?.exists())
    }

    /// 写入或删除 Linux 开机自启 desktop 文件。
    pub(super) fn set_enabled(enabled: bool) -> anyhow::Result<()> {
        let path = desktop_path()?;
        if !enabled {
            return match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
                Err(error) => Err(CogxError::internal(format!(
                    "failed to remove autostart desktop file {}: {error}",
                    path.display()
                ))
                .into()),
            };
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                CogxError::internal(format!(
                    "failed to create autostart directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        let exe = current_exe_text()?;
        let content = format!(
            "[Desktop Entry]\nType=Application\nName=CogX\nExec=\"{exe}\"\nX-GNOME-Autostart-enabled=true\n"
        );
        fs::write(&path, content).map_err(|error| {
            CogxError::internal(format!(
                "failed to write autostart desktop file {}: {error}",
                path.display()
            ))
            .into()
        })
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
mod imp {
    use cogx_core::CogxError;
    use cogx_core::contract::ErrorCode;

    /// 其它平台不支持开机自启，直接返回 NOT_SUPPORTED。
    pub(super) fn is_enabled() -> anyhow::Result<bool> {
        Err(CogxError::new(
            ErrorCode::NotSupported,
            "autostart is not supported on this platform",
        )
        .into())
    }

    /// 其它平台不支持开机自启，直接返回 NOT_SUPPORTED。
    pub(super) fn set_enabled(_enabled: bool) -> anyhow::Result<()> {
        Err(CogxError::new(
            ErrorCode::NotSupported,
            "autostart is not supported on this platform",
        )
        .into())
    }
}
