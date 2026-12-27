//! 平台能力：系统 locale 检测与界面语言映射，供启动早期提示与 settings.json 初始化使用。

#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::process::Command;

use cogx_core::contract::UiLanguage;

/// 把系统 locale 标签映射为具体界面语言：`zh` 开头为简体中文，其余有效标签为英文；
/// 空值、`C`、`POSIX` 等非语言标签返回 None。
pub fn map_locale(tag: &str) -> Option<UiLanguage> {
    let trimmed = tag.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "c" || lower == "posix" {
        return None;
    }
    if lower.starts_with("zh") {
        return Some(UiLanguage::ZhCn);
    }
    if lower
        .chars()
        .any(|character| character.is_ascii_alphabetic())
    {
        return Some(UiLanguage::En);
    }
    None
}

/// 读取当前系统 locale 标签：优先环境变量，macOS 补充 AppleLocale / AppleLanguages，Windows 查询注册表。
pub fn system_locale_tag() -> Option<String> {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        let Ok(value) = std::env::var(key) else {
            continue;
        };
        if map_locale(&value).is_some() {
            return Some(value);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(value) = read_command_output("defaults", &["read", "-g", "AppleLocale"]) {
            return Some(value);
        }
        if let Some(value) = read_command_output("defaults", &["read", "-g", "AppleLanguages"])
            && let Some(first) = value.split(',').next()
        {
            let cleaned = first.trim_matches(|character: char| {
                character.is_whitespace() || matches!(character, '(' | ')' | '"')
            });
            if !cleaned.is_empty() {
                return Some(cleaned.to_string());
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        let mut command = Command::new("reg");
        command.args([
            "query",
            r"HKCU\Control Panel\International",
            "/v",
            "LocaleName",
        ]);
        super::process::hide_console_window(&mut command);
        let output = command.output().ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            if line.contains("LocaleName") {
                return line
                    .split_whitespace()
                    .last()
                    .map(|value| value.to_string());
            }
        }
        None
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

/// 读取系统语言并映射为具体界面语言；取不到或无法识别时回退默认语言 `zh-cn`。
pub fn system_language() -> UiLanguage {
    system_locale_tag()
        .as_deref()
        .and_then(map_locale)
        .unwrap_or_default()
}

// 执行系统命令并读取标准输出文本；命令不可用、失败或输出为空时返回 None。
#[cfg(target_os = "macos")]
fn read_command_output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

#[cfg(test)]
mod tests {
    use super::map_locale;
    use cogx_core::contract::UiLanguage;

    // 覆盖：中文 locale 归为简体中文，其他有效语言归为英文，非语言标签返回 None。
    #[test]
    fn maps_locale_tags_to_supported_languages() {
        assert_eq!(map_locale("zh-CN"), Some(UiLanguage::ZhCn));
        assert_eq!(map_locale("zh_CN.UTF-8"), Some(UiLanguage::ZhCn));
        assert_eq!(map_locale("zh-Hans-CN"), Some(UiLanguage::ZhCn));
        assert_eq!(map_locale("en-US"), Some(UiLanguage::En));
        assert_eq!(map_locale("ja_JP.UTF-8"), Some(UiLanguage::En));
        assert_eq!(map_locale(""), None);
        assert_eq!(map_locale("C"), None);
        assert_eq!(map_locale("POSIX"), None);
        assert_eq!(map_locale("123"), None);
    }
}
