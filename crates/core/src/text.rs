//! 通用文本辅助：不依赖平台与 UI 的简单字节查找。

/// 大小写不敏感查找 ASCII 子串，从 `from` 开始返回原始字节偏移。
pub fn find_ascii_case_insensitive(bytes: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || bytes.len() < needle.len() || from > bytes.len() - needle.len() {
        return None;
    }
    for start in from..=bytes.len() - needle.len() {
        let mut matched = true;
        for (offset, expected) in needle.iter().enumerate() {
            if !bytes[start + offset].eq_ignore_ascii_case(expected) {
                matched = false;
                break;
            }
        }
        if matched {
            return Some(start);
        }
    }
    None
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::find_ascii_case_insensitive;

    // 覆盖：ASCII 大小写不敏感查找与起始偏移边界。
    #[test]
    fn finds_ascii_substring_ignoring_case() {
        assert_eq!(
            find_ascii_case_insensitive(b"xxURL(yy", b"url(", 0),
            Some(2)
        );
        assert_eq!(find_ascii_case_insensitive(b"url(a)", b"url(", 4), None);
        assert_eq!(find_ascii_case_insensitive(b"url(", b"url(", 5), None);
        assert_eq!(find_ascii_case_insensitive(b"", b"url(", 0), None);
    }
}
