//! 平台能力：读取当前系统手动 HTTP/HTTPS 代理，供控制中心“读取系统代理”按钮回填输入框。

/// 读取当前系统代理；未配置或无法解析时返回 None。
pub fn system_proxy() -> anyhow::Result<Option<String>> {
    imp::system_proxy()
}

// 把主机与端口拼成合法代理地址；主机本身带协议时直接保留。
fn build_proxy_url(host: &str, port: Option<&str>, scheme: &str) -> Option<String> {
    let trimmed = host.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("://") {
        return Some(trimmed.to_string());
    }
    match port.map(str::trim).filter(|value| !value.is_empty()) {
        Some(port) => Some(format!("{scheme}://{trimmed}:{port}")),
        None => Some(format!("{scheme}://{trimmed}")),
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::process::Command;

    use super::build_proxy_url;
    use crate::platform::process::hide_console_window;

    const INTERNET_SETTINGS_KEY: &str =
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

    // 读取一个注册表字符串/数值，输出最后一段值文本。
    fn query_registry_value(name: &str) -> Option<String> {
        let mut command = Command::new("reg");
        command.args(["query", INTERNET_SETTINGS_KEY, "/v", name]);
        hide_console_window(&mut command);
        let output = command.output().ok()?;
        if !output.status.success() {
            return None;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let trimmed = line.trim();
            if !trimmed.starts_with(name) {
                continue;
            }
            let mut parts = trimmed.split_whitespace();
            let _key = parts.next()?;
            let _kind = parts.next()?;
            let value: Vec<&str> = parts.collect();
            if value.is_empty() {
                return None;
            }
            return Some(value.join(" "));
        }
        None
    }

    // 从 ProxyServer 文本中取 HTTP/HTTPS 代理；支持 `host:port` 与 `http=...;https=...` 两种格式。
    fn parse_proxy_server(raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        if !trimmed.contains('=') {
            return build_proxy_url(trimmed, None, "http");
        }
        let mut http = None;
        let mut https = None;
        let mut socks = None;
        for part in trimmed.split(';') {
            let Some((scheme, value)) = part.split_once('=') else {
                continue;
            };
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            match scheme.trim().to_ascii_lowercase().as_str() {
                "http" => http = Some(value.to_string()),
                "https" => https = Some(value.to_string()),
                "socks" => socks = Some(value.to_string()),
                _ => {}
            }
        }
        if let Some(value) = https.or(http) {
            return build_proxy_url(&value, None, "http");
        }
        socks.and_then(|value| build_proxy_url(&value, None, "socks5"))
    }

    /// Windows 读取 Internet Settings 中的 ProxyEnable 与 ProxyServer。
    pub(super) fn system_proxy() -> anyhow::Result<Option<String>> {
        let enabled = query_registry_value("ProxyEnable").unwrap_or_else(|| "0".to_string());
        if enabled.trim() != "1" {
            return Ok(None);
        }
        let Some(server) = query_registry_value("ProxyServer") else {
            return Ok(None);
        };
        Ok(parse_proxy_server(&server))
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::process::Command;

    use super::build_proxy_url;

    // 解析 `scutil --proxy` 输出的键值对。
    fn parse_scutil(output: &str, key: &str) -> Option<String> {
        for line in output.lines() {
            let Some((left, right)) = line.split_once(':') else {
                continue;
            };
            if left.trim() == key {
                let value = right.trim();
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
        None
    }

    /// macOS 读取 scutil --proxy 的 HTTP/HTTPS 手动代理。
    pub(super) fn system_proxy() -> anyhow::Result<Option<String>> {
        let output = Command::new("scutil").arg("--proxy").output();
        let output = match output {
            Ok(value) if value.status.success() => value,
            _ => return Ok(None),
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        for (enable_key, host_key, port_key, scheme) in [
            ("HTTPEnable", "HTTPProxy", "HTTPPort", "http"),
            ("HTTPSEnable", "HTTPSProxy", "HTTPSPort", "http"),
        ] {
            if parse_scutil(&stdout, enable_key).as_deref() != Some("1") {
                continue;
            }
            let Some(host) = parse_scutil(&stdout, host_key) else {
                continue;
            };
            let port = parse_scutil(&stdout, port_key);
            if let Some(url) = build_proxy_url(&host, port.as_deref(), scheme) {
                return Ok(Some(url));
            }
        }
        Ok(None)
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod imp {
    use super::build_proxy_url;

    /// 其它平台从环境变量读取代理；没有统一系统代理配置。
    pub(super) fn system_proxy() -> anyhow::Result<Option<String>> {
        for key in ["https_proxy", "HTTPS_PROXY", "http_proxy", "HTTP_PROXY"] {
            if let Ok(value) = std::env::var(key)
                && !value.trim().is_empty()
            {
                return Ok(build_proxy_url(&value, None, "http"));
            }
        }
        Ok(None)
    }
}
