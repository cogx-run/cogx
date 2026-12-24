//! CSS `url(...)` 扫描：统一定位每段引用的位置与值，供主题校验、内联与注入改写复用。

use crate::text::find_ascii_case_insensitive;

/// 一段合法 `url(...)` 的字节位置与引用值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CssUrlMatch {
    /// `url(` 起点在 CSS 文本中的字节下标。
    pub start: usize,
    /// 引用值起点（跳过 `url(`、空白与可选引号）。
    pub value_start: usize,
    /// 引用值终点（不含可选引号）。
    pub value_end: usize,
    /// 闭合 `)` 之后的字节下标。
    pub end: usize,
    /// 去掉首尾空白后的引用值。
    pub value: String,
}

/// `url(...)` 语法不完整的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CssUrlSyntaxError {
    /// 带引号的字符串没有闭合引号。
    UnterminatedString,
    /// 缺少闭合括号。
    Unclosed,
}

impl CssUrlSyntaxError {
    /// 语法错误的中文诊断文本。
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::UnterminatedString => "url string is not terminated",
            Self::Unclosed => "url is not closed",
        }
    }
}

/// 一次完整扫描的结果：合法匹配列表，或遇到语法错误时的已匹配项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CssUrlScan {
    /// 扫描完成，返回全部合法 `url(...)`。
    Complete(Vec<CssUrlMatch>),
    /// 遇到语法错误；`matches` 为错误位置之前已解析的合法项。
    Malformed {
        /// 错误之前已解析的合法项。
        matches: Vec<CssUrlMatch>,
        /// 语法错误原因。
        error: CssUrlSyntaxError,
    },
}

impl CssUrlScan {
    /// 取已解析的合法匹配项（语法错误时返回错误之前的项）。
    pub(crate) fn matches(&self) -> &[CssUrlMatch] {
        match self {
            Self::Complete(matches) => matches,
            Self::Malformed { matches, .. } => matches,
        }
    }
}

/// 扫描 CSS 文本中的全部 `url(...)`；跳过标识符内的伪匹配（如 `myurl(`）。
pub(crate) fn scan_css_urls(css: &str) -> CssUrlScan {
    let bytes = css.as_bytes();
    let mut matches: Vec<CssUrlMatch> = Vec::new();
    let mut cursor = 0usize;
    while let Some(found) = find_ascii_case_insensitive(bytes, b"url(", cursor) {
        if found > 0 {
            let previous = bytes[found - 1];
            if previous.is_ascii_alphanumeric() || previous == b'-' || previous == b'_' {
                cursor = found + 4;
                continue;
            }
        }
        let mut index = found + 4;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let quote = if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
            let mark = bytes[index];
            index += 1;
            Some(mark)
        } else {
            None
        };
        let value_start = index;
        let value_end;
        let after_value;
        if let Some(mark) = quote {
            while index < bytes.len() && bytes[index] != mark {
                index += 1;
            }
            if index >= bytes.len() {
                return CssUrlScan::Malformed {
                    matches,
                    error: CssUrlSyntaxError::UnterminatedString,
                };
            }
            value_end = index;
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index >= bytes.len() || bytes[index] != b')' {
                return CssUrlScan::Malformed {
                    matches,
                    error: CssUrlSyntaxError::Unclosed,
                };
            }
            after_value = index + 1;
        } else {
            while index < bytes.len() && bytes[index] != b')' {
                index += 1;
            }
            if index >= bytes.len() {
                return CssUrlScan::Malformed {
                    matches,
                    error: CssUrlSyntaxError::Unclosed,
                };
            }
            value_end = index;
            after_value = index + 1;
        }
        let value = String::from_utf8_lossy(&bytes[value_start..value_end])
            .trim()
            .to_string();
        matches.push(CssUrlMatch {
            start: found,
            value_start,
            value_end,
            end: after_value,
            value,
        });
        cursor = after_value;
    }
    CssUrlScan::Complete(matches)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::CssUrlScan;
    use super::CssUrlSyntaxError;
    use super::scan_css_urls;

    // 覆盖：带引号、不带引号与大小写混合的 url 都能解析出值与准确位置。
    #[test]
    fn scans_quoted_unquoted_and_mixed_case_urls() {
        let css = "a { background: URL('./bg.png'); } b { background: url(icon.svg); }";
        let scan = scan_css_urls(css);
        assert!(matches!(scan, CssUrlScan::Complete(_)));
        let matches = scan.matches();
        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].value, "./bg.png");
        assert_eq!(matches[0].start, 16);
        assert_eq!(&css[matches[0].start..matches[0].end], "URL('./bg.png')");
        assert_eq!(matches[1].value, "icon.svg");
        assert_eq!(&css[matches[1].start..matches[1].end], "url(icon.svg)");
    }

    // 覆盖：标识符内的 url( 被跳过，不会误当成引用。
    #[test]
    fn skips_identifier_prefixed_url_tokens() {
        let css = ".myurl(foo) { background: url(real.png); }";
        let scan = scan_css_urls(css);
        let matches = scan.matches();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].value, "real.png");
    }

    // 覆盖：未闭合引号与未闭合括号分别返回对应语法错误，并保留之前的合法匹配。
    #[test]
    fn reports_malformed_urls_with_prefix_matches() {
        let unterminated =
            scan_css_urls("a { background: url(a.png); } b { background: url('oops); }");
        match unterminated {
            CssUrlScan::Malformed { matches, error } => {
                assert_eq!(error, CssUrlSyntaxError::UnterminatedString);
                assert_eq!(matches.len(), 1);
                assert_eq!(matches[0].value, "a.png");
            }
            other => panic!("unexpected scan result: {other:?}"),
        }
        let unclosed = scan_css_urls("background: url(no-close;");
        match unclosed {
            CssUrlScan::Malformed { matches, error } => {
                assert_eq!(error, CssUrlSyntaxError::Unclosed);
                assert!(matches.is_empty());
            }
            other => panic!("unexpected scan result: {other:?}"),
        }
    }
}
