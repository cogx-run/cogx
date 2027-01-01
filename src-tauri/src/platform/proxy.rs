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

// 从 ProxyServer 文本中取 HTTP/HTTPS 代理；支持 `host:port` 与 `http=...;https=...` 两种格式。
#[cfg(any(target_os = "windows", test))]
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

#[cfg(target_os = "windows")]
mod imp {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    use super::parse_proxy_server;
    use crate::platform::win_registry::RegKey;

    /// Internet Settings 子键：系统代理开关与代理服务器地址。
    const INTERNET_SETTINGS_SUBKEY: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";

    /// Windows 直接读取注册表 API 的 ProxyEnable 与 ProxyServer，不启动 reg 命令。
    pub(super) fn system_proxy() -> anyhow::Result<Option<String>> {
        let Some(key) = RegKey::open(HKEY_CURRENT_USER, INTERNET_SETTINGS_SUBKEY) else {
            return Ok(None);
        };
        let enabled = key.dword("ProxyEnable").unwrap_or(0);
        if enabled == 0 {
            return Ok(None);
        }
        let Some(server) = key.string("ProxyServer") else {
            return Ok(None);
        };
        Ok(parse_proxy_server(&server))
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;
    use std::ptr::NonNull;

    use objc2_core_foundation::CFDictionary;
    use objc2_core_foundation::CFNumber;
    use objc2_core_foundation::CFRetained;
    use objc2_core_foundation::CFString;
    use objc2_core_foundation::CFType;

    use super::build_proxy_url;

    // SystemConfiguration 框架的官方接口：SCDynamicStoreCopyProxies 返回当前系统代理字典。
    #[link(name = "SystemConfiguration", kind = "framework")]
    unsafe extern "C" {
        fn SCDynamicStoreCopyProxies(store: *const c_void) -> *const c_void;
    }

    /// macOS 通过 SystemConfiguration 的 SCDynamicStoreCopyProxies 读取 HTTP/HTTPS 手动代理。
    pub(super) fn system_proxy() -> anyhow::Result<Option<String>> {
        let Some(proxies) = copy_proxies() else {
            return Ok(None);
        };
        for (enable_key, host_key, port_key, scheme) in [
            ("HTTPEnable", "HTTPProxy", "HTTPPort", "http"),
            ("HTTPSEnable", "HTTPSProxy", "HTTPSPort", "http"),
        ] {
            if !flag_enabled(&proxies, enable_key) {
                continue;
            }
            let Some(host) = string_value(&proxies, host_key) else {
                continue;
            };
            let port = integer_value(&proxies, port_key);
            let port_text = port.map(|value| value.to_string());
            if let Some(url) = build_proxy_url(&host, port_text.as_deref(), scheme) {
                return Ok(Some(url));
            }
        }
        Ok(None)
    }

    // 取系统代理字典：Copy 规则规定返回值由调用方持有，交给 CFRetained 管理释放。
    fn copy_proxies() -> Option<CFRetained<CFDictionary<CFString, CFType>>> {
        let raw = unsafe { SCDynamicStoreCopyProxies(std::ptr::null()) };
        let pointer = NonNull::new(raw as *mut CFDictionary<CFString, CFType>)?;
        Some(unsafe { CFRetained::from_raw(pointer) })
    }

    // 按键名查代理字典；键不存在返回 None。
    fn lookup(
        dictionary: &CFDictionary<CFString, CFType>,
        key: &str,
    ) -> Option<CFRetained<CFType>> {
        let cf_key = CFString::from_str(key);
        dictionary.get(&cf_key)
    }

    // 读取字典中的整数值（端口与开关）；键缺失或类型不符返回 None。
    fn integer_value(dictionary: &CFDictionary<CFString, CFType>, key: &str) -> Option<i32> {
        let value = lookup(dictionary, key)?;
        let number = value.downcast_ref::<CFNumber>()?;
        number.as_i32()
    }

    // 读取字典中的字符串值（代理主机）；键缺失、类型不符或空串返回 None。
    fn string_value(dictionary: &CFDictionary<CFString, CFType>, key: &str) -> Option<String> {
        let value = lookup(dictionary, key)?;
        let text = value.downcast_ref::<CFString>()?;
        let output = text.to_string();
        let trimmed = output.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }

    // 读取字典中的 0/1 开关（HTTPEnable / HTTPSEnable）。
    fn flag_enabled(dictionary: &CFDictionary<CFString, CFType>, key: &str) -> bool {
        integer_value(dictionary, key)
            .map(|value| value != 0)
            .unwrap_or(false)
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

#[cfg(test)]
mod tests {
    use super::build_proxy_url;
    #[cfg(any(target_os = "windows", test))]
    use super::parse_proxy_server;

    // 覆盖：代理地址拼接自动补协议与端口。
    #[test]
    fn builds_proxy_url_with_scheme_and_port() {
        assert_eq!(
            build_proxy_url("127.0.0.1", Some("7890"), "http").as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            build_proxy_url("http://127.0.0.1:7890", Some("8080"), "http").as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(build_proxy_url("  ", None, "http"), None);
    }

    // 覆盖：ProxyServer 的单主机与分协议两种写法都能解析出可用代理地址。
    #[test]
    fn parses_proxy_server_formats() {
        assert_eq!(
            parse_proxy_server("127.0.0.1:7890").as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            parse_proxy_server("http=127.0.0.1:8080;https=127.0.0.1:8443").as_deref(),
            Some("http://127.0.0.1:8443")
        );
        assert_eq!(
            parse_proxy_server("socks=127.0.0.1:1080").as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
        assert_eq!(parse_proxy_server("   "), None);
    }
}
