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
