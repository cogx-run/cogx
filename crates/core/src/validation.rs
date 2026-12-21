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

/// 归一化网络权限主机名：忽略大小写与端口，校验为合法主机名；非法输入返回 None。
///
/// 允许 `example.com:443` 这类带端口写法，端口本身不参与匹配。
pub fn normalize_network_host(raw: &str) -> Option<String> {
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
    let hostname = if let Some((host, port)) = trimmed.split_once(':') {
        if host.is_empty() || port.is_empty() || port.contains(':') || port.contains('.') {
            return None;
        }
        if !port.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        host
    } else {
        trimmed
    };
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
    use super::normalize_network_host;

    // 覆盖：大小写、端口与尾点被忽略，非法主机名返回 None。
    #[test]
    fn normalizes_network_hosts_ignoring_case_and_port() {
        assert_eq!(
            normalize_network_host(" API.Example.com:443 "),
            Some("api.example.com".to_string())
        );
        assert_eq!(
            normalize_network_host("api.example.com."),
            Some("api.example.com".to_string())
        );
        assert_eq!(normalize_network_host("example.com:abc"), None);
        assert_eq!(normalize_network_host("exa mple.com"), None);
        assert_eq!(normalize_network_host(""), None);
        assert_eq!(normalize_network_host("a..b"), None);
    }
}
