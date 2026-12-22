// 系统接入 API：网络代理配置与开机自启开关（控制中心专属）。

use std::sync::Arc;

use cogx_core::CogxError;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// `system.proxy_set` 入参：代理地址，传 null 清除。
#[derive(Debug, Deserialize)]
struct ProxySetParams {
    #[serde(default)]
    proxy: Option<String>,
}

/// `system.autostart_set` 入参：是否开机自启。
#[derive(Debug, Deserialize)]
struct AutostartSetParams {
    enabled: bool,
}

/// 读取当前网络代理配置；未配置时为 null。
pub(super) fn handle_system_proxy_get(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let settings = state.settings().get();
    Ok(json!({ "proxy": settings.network_proxy }))
}

/// 设置或清除网络代理；地址必须是 http/https/socks5/socks5h 协议。
pub(super) fn handle_system_proxy_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ProxySetParams = parse_params(params, "system.proxy_set")?;
    let updated = state.settings().set_network_proxy(parsed.proxy)?;
    state.logger().log_system(
        "info",
        None,
        None,
        "system.proxy",
        "UPDATED",
        Some(if updated.network_proxy.is_some() {
            "proxy=set"
        } else {
            "proxy=cleared"
        }),
    );
    Ok(json!({ "proxy": updated.network_proxy }))
}

/// 读取当前开机自启状态。
pub(super) fn handle_system_autostart_get(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let _ = state;
    let enabled = platform::is_enabled()?;
    Ok(json!({ "enabled": enabled }))
}

/// 开启或关闭开机自启；立即生效并返回最新状态。
pub(super) fn handle_system_autostart_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: AutostartSetParams = parse_params(params, "system.autostart_set")?;
    platform::set_enabled(parsed.enabled)?;
    state.logger().log_system(
        "info",
        None,
        None,
        "system.autostart",
        if parsed.enabled {
            "ENABLED"
        } else {
            "DISABLED"
        },
        None,
    );
    Ok(json!({ "enabled": parsed.enabled }))
}

// 读取当前可执行文件路径文本，失败归为内部错误。
fn current_exe_text() -> anyhow::Result<String> {
    let path = std::env::current_exe().map_err(|error| {
        CogxError::internal(format!("failed to resolve current executable: {error}"))
    })?;
    Ok(path.to_string_lossy().to_string())
}

// 取当前用户主目录：优先 HOME，其次 USERPROFILE。
fn home_directory() -> Option<std::path::PathBuf> {
    let home = match std::env::var("HOME") {
        Ok(value) if !value.is_empty() => Some(value),
        _ => match std::env::var("USERPROFILE") {
            Ok(value) if !value.is_empty() => Some(value),
            _ => None,
        },
    };
    home.map(std::path::PathBuf::from)
}

#[cfg(target_os = "macos")]
mod platform {
    use std::fs;
    use std::io::ErrorKind;
    use std::path::PathBuf;

    use cogx_core::CogxError;

    use super::current_exe_text;
    use super::home_directory;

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
mod platform {
    use std::process::Command;
    use std::process::Stdio;

    use cogx_core::CogxError;

    use super::current_exe_text;

    const RUN_KEY: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE_NAME: &str = "CogX";

    /// 读取 Windows 开机自启状态：查询 HKCU Run 注册表项。
    pub(super) fn is_enabled() -> anyhow::Result<bool> {
        let status = Command::new("reg")
            .args(["query", RUN_KEY, "/v", VALUE_NAME])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|error| {
                CogxError::internal(format!("failed to query autostart registry: {error}"))
            })?;
        Ok(status.success())
    }

    /// 写入或删除 Windows 开机自启注册表项。
    pub(super) fn set_enabled(enabled: bool) -> anyhow::Result<()> {
        if enabled {
            let exe = current_exe_text()?;
            let command = format!("\"{exe}\"");
            let status = Command::new("reg")
                .args([
                    "add", RUN_KEY, "/v", VALUE_NAME, "/t", "REG_SZ", "/d", &command, "/f",
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|error| {
                    CogxError::internal(format!("failed to write autostart registry: {error}"))
                })?;
            if !status.success() {
                return Err(CogxError::internal("failed to write autostart registry").into());
            }
            return Ok(());
        }
        let _ = Command::new("reg")
            .args(["delete", RUN_KEY, "/v", VALUE_NAME, "/f"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        Ok(())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use std::fs;
    use std::io::ErrorKind;
    use std::path::PathBuf;

    use cogx_core::CogxError;

    use super::current_exe_text;
    use super::home_directory;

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
mod platform {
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
