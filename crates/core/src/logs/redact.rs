//! 日志脱敏：移除磁盘绝对路径与系统用户名，保留文件名便于快速定位。

use std::sync::OnceLock;

use regex::Captures;
use regex::Regex;

// 匹配 Unix 绝对路径（至少一段），保留前缀字符以便替换后语法不变。
fn unix_path_regex() -> Option<&'static Regex> {
    static PATTERN: OnceLock<Option<Regex>> = OnceLock::new();
    PATTERN
        .get_or_init(|| {
            Regex::new(r#"(^|[\s(=:,'"\[{])(/(?:[A-Za-z0-9._-]+/)*[A-Za-z0-9._-]+)"#).ok()
        })
        .as_ref()
}

// 匹配 Windows 盘符绝对路径。
fn windows_path_regex() -> Option<&'static Regex> {
    static PATTERN: OnceLock<Option<Regex>> = OnceLock::new();
    PATTERN
        .get_or_init(|| Regex::new(r#"(^|[\s(=:,'"\[{])([A-Za-z]:[\\/][^\s"'<>]+)"#).ok())
        .as_ref()
}

// 匹配 file:// 绝对地址。
fn file_url_regex() -> Option<&'static Regex> {
    static PATTERN: OnceLock<Option<Regex>> = OnceLock::new();
    PATTERN
        .get_or_init(|| Regex::new(r#"file://[^\s"'<>]+"#).ok())
        .as_ref()
}

// 匹配紧跟在 token / Bearer 标记后的 32 位十六进制令牌，作为日志脱敏兜底。
fn token_regex() -> Option<&'static Regex> {
    static PATTERN: OnceLock<Option<Regex>> = OnceLock::new();
    PATTERN
        .get_or_init(|| Regex::new(r#"(?i)(token[\s"':=]+|bearer\s+)[0-9a-f]{32}"#).ok())
        .as_ref()
}

// 取路径最后一段作为可定位的文件名，空路径返回空串。
fn path_basename(raw: &str) -> &str {
    raw.rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or("")
}

// 把匹配到的绝对路径替换成 `<path>/<文件名>`，保留文件名便于定位。
fn replace_path(captures: &Captures<'_>, path_index: usize, prefix_index: Option<usize>) -> String {
    let path = captures
        .get(path_index)
        .map(|item| item.as_str())
        .unwrap_or("");
    let basename = path_basename(path);
    let replacement = if basename.is_empty() {
        "<path>".to_string()
    } else {
        format!("<path>/{basename}")
    };
    match prefix_index.and_then(|index| captures.get(index)) {
        Some(prefix) => format!("{}{}", prefix.as_str(), replacement),
        None => replacement,
    }
}

/// 递归清洗 JSON 值中的所有字符串字段，用于日志落盘与读取时统一脱敏。
pub fn sanitize_json_strings(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::String(text) => {
            *text = sanitize_log_text(text);
        }
        serde_json::Value::Array(items) => {
            for item in items {
                sanitize_json_strings(item);
            }
        }
        serde_json::Value::Object(map) => {
            for item in map.values_mut() {
                sanitize_json_strings(item);
            }
        }
        _ => {}
    }
}

/// 脱敏单条日志文本：绝对路径只保留文件名，不暴露系统用户名与中间目录。
pub fn sanitize_log_text(text: &str) -> String {
    let mut output = text.to_string();
    if let Some(pattern) = file_url_regex() {
        output = pattern
            .replace_all(&output, |captures: &Captures<'_>| {
                let raw = captures.get(0).map(|item| item.as_str()).unwrap_or("");
                let basename = path_basename(raw);
                if basename.is_empty() {
                    "<path>".to_string()
                } else {
                    format!("<path>/{basename}")
                }
            })
            .into_owned();
    }
    if let Some(pattern) = unix_path_regex() {
        output = pattern
            .replace_all(&output, |captures: &Captures<'_>| {
                replace_path(captures, 2, Some(1))
            })
            .into_owned();
    }
    if let Some(pattern) = windows_path_regex() {
        output = pattern
            .replace_all(&output, |captures: &Captures<'_>| {
                replace_path(captures, 2, Some(1))
            })
            .into_owned();
    }
    if let Some(pattern) = token_regex() {
        output = pattern
            .replace_all(&output, |captures: &Captures<'_>| {
                let prefix = captures.get(1).map(|item| item.as_str()).unwrap_or("");
                format!("{prefix}<token>")
            })
            .into_owned();
    }
    output
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::sanitize_json_strings;
    use super::sanitize_log_text;

    // 覆盖：Unix 用户目录与普通绝对路径脱敏，保留文件名。
    #[test]
    fn redacts_unix_paths_and_keeps_basename() {
        let text = "open /Users/alice/ws/notes/a.txt failed";
        assert_eq!(sanitize_log_text(text), "open <path>/a.txt failed");
        let text = "failed to read /home/bob/.cogx/config/local.demo.json";
        assert_eq!(
            sanitize_log_text(text),
            "failed to read <path>/local.demo.json"
        );
    }

    // 覆盖：Windows 路径与 file URL 脱敏，普通文本和 URL 不被误伤。
    #[test]
    fn redacts_windows_and_file_urls_without_touching_urls() {
        let text = r"open C:\Users\alice\AppData\Local\cogx\logs\a.jsonl failed";
        assert_eq!(sanitize_log_text(text), "open <path>/a.jsonl failed");
        let text = "export file:///Users/alice/out/export.jsonl done";
        assert_eq!(sanitize_log_text(text), "export <path>/export.jsonl done");
        let text = "GET http://cogx.localhost:51234/__plugin_api/ws";
        assert_eq!(sanitize_log_text(text), text);
    }

    // 覆盖：JSON 记录内所有字符串字段统一脱敏，不遗漏 event/result 等字段。
    #[test]
    fn sanitizes_all_json_string_fields() {
        let mut value = serde_json::json!({
            "event": "storage.read",
            "result": "NOT_FOUND",
            "message": "open /Users/alice/ws/a.txt failed",
        });
        sanitize_json_strings(&mut value);
        assert_eq!(value["event"], "storage.read");
        assert_eq!(value["message"], "open <path>/a.txt failed");
    }

    // 覆盖：紧跟在 token / Bearer 后的 32 位十六进制令牌被脱敏，普通 32 位字符串不动。
    #[test]
    fn redacts_tokens_after_markers() {
        let token = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            sanitize_log_text(&format!("token={token} rejected")),
            "token=<token> rejected"
        );
        assert_eq!(
            sanitize_log_text(&format!("Authorization: Bearer {token}")),
            "Authorization: Bearer <token>"
        );
        let staging = "staging=0123456789abcdef0123456789abcdef";
        assert_eq!(sanitize_log_text(staging), staging);
    }
}
