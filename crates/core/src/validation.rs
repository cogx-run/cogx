//! 共享校验规则：跨模块复用的稳定文本格式判断。

/// 判断字符串是否为 32 位小写十六进制文本。
///
/// 令牌、导入 staging_id、挂载源哈希后缀共用同一规则，避免多处手写校验漂移。
pub fn is_lower_hex_32(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 32 {
        return false;
    }
    for byte in bytes {
        let valid = byte.is_ascii_digit() || (b'a'..=b'f').contains(byte);
        if !valid {
            return false;
        }
    }
    true
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::is_lower_hex_32;

    // 覆盖：长度、大小写与非法字符边界。
    #[test]
    fn validates_lower_hex_32() {
        assert!(is_lower_hex_32("0123456789abcdef0123456789abcdef"));
        assert!(!is_lower_hex_32(""));
        assert!(!is_lower_hex_32("0123456789abcdef0123456789abcde"));
        assert!(!is_lower_hex_32("0123456789abcdef0123456789abcdef0"));
        assert!(!is_lower_hex_32("0123456789ABCDEF0123456789abcdef"));
        assert!(!is_lower_hex_32("0123456789abcdef0123456789abcdeg"));
    }
}

/// 归一化网络权限主机项：忽略大小写与尾点，保留合规端口（1–65535）；非法输入返回 None。
///
/// 不带端口的主机项匹配该主机的任意端口；带端口的项只匹配该端口。
pub fn normalize_network_host(raw: &str) -> Option<String> {
    let (host, port) = parse_network_host_port(raw)?;
    match port {
        Some(port) => Some(format!("{host}:{port}")),
        None => Some(host),
    }
}

/// 判断一条网络授权项是否放行目标主机与端口。
///
/// 授权项不带端口时匹配该主机任意端口；带端口时只匹配同一端口。
pub fn network_host_matches(allowed: &str, target_host: &str, target_port: Option<u16>) -> bool {
    let Some((allowed_host, allowed_port)) = parse_network_host_port(allowed) else {
        return false;
    };
    if allowed_host != target_host {
        return false;
    }
    match allowed_port {
        None => true,
        Some(port) => target_port == Some(port),
    }
}

// 解析网络主机项为（归一化主机名, 可选端口）；空串、非法字符与非法端口返回 None。
fn parse_network_host_port(raw: &str) -> Option<(String, Option<u16>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return None;
    }
    let (hostname, port) = if let Some((host, port)) = trimmed.split_once(':') {
        if host.is_empty() || port.is_empty() || port.contains(':') || port.contains('.') {
            return None;
        }
        if !port.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let Ok(value) = port.parse::<u16>() else {
            return None;
        };
        if value == 0 {
            return None;
        }
        (host, Some(value))
    } else {
        (trimmed, None)
    };
    let normalized = normalize_hostname(hostname)?;
    Some((normalized, port))
}

// 归一化裸主机名：去尾点、转小写并校验字符与长度。
fn normalize_hostname(hostname: &str) -> Option<String> {
    let normalized = hostname.trim_end_matches('.').to_ascii_lowercase();
    if normalized.is_empty() || normalized.len() > 253 {
        return None;
    }
    if normalized.starts_with('.') || normalized.ends_with('.') || normalized.contains("..") {
        return None;
    }
    let valid = normalized.bytes().all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.' || byte == b'-'
    });
    if !valid {
        return None;
    }
    Some(normalized)
}

#[cfg(test)]
mod network_host_tests {
    use super::network_host_matches;
    use super::normalize_network_host;

    // 覆盖：大小写、尾点归一，端口保留并规范化，非法主机或端口返回 None。
    #[test]
    fn normalizes_network_hosts_with_optional_port() {
        assert_eq!(
            normalize_network_host(" API.Example.com:443 "),
            Some("api.example.com:443".to_string())
        );
        assert_eq!(
            normalize_network_host("127.0.0.1:8080"),
            Some("127.0.0.1:8080".to_string())
        );
        assert_eq!(
            normalize_network_host("api.example.com."),
            Some("api.example.com".to_string())
        );
        assert_eq!(normalize_network_host("example.com:0"), None);
        assert_eq!(normalize_network_host("example.com:65536"), None);
        assert_eq!(normalize_network_host("example.com:abc"), None);
        assert_eq!(normalize_network_host("exa mple.com"), None);
        assert_eq!(normalize_network_host(""), None);
        assert_eq!(normalize_network_host("a..b"), None);
    }

    // 覆盖：不带端口的授权匹配任意端口，带端口的授权只匹配同一端口。
    #[test]
    fn matches_hosts_with_and_without_port() {
        assert!(network_host_matches(
            "api.example.com",
            "api.example.com",
            Some(443)
        ));
        assert!(network_host_matches(
            "api.example.com",
            "api.example.com",
            Some(8080)
        ));
        assert!(network_host_matches(
            "127.0.0.1:8080",
            "127.0.0.1",
            Some(8080)
        ));
        assert!(!network_host_matches(
            "127.0.0.1:8080",
            "127.0.0.1",
            Some(9000)
        ));
        assert!(!network_host_matches(
            "127.0.0.1:8080",
            "localhost",
            Some(8080)
        ));
        assert!(!network_host_matches(
            "127.0.0.1:bad",
            "127.0.0.1",
            Some(8080)
        ));
    }
}
