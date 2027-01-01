//! 平台能力：系统 locale 检测与界面语言映射，供启动早期提示与 settings.json 初始化使用。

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

/// 读取当前系统 locale 标签：优先环境变量，Windows 调用 GetUserDefaultLocaleName，macOS 用 NSLocale。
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
        // Apple Foundation：NSLocale.currentLocale 返回用户当前区域标识（如 zh_CN / en_US）。
        let locale = objc2_foundation::NSLocale::currentLocale();
        let tag = locale.localeIdentifier().to_string();
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
    #[cfg(target_os = "windows")]
    {
        // 微软文档：GetUserDefaultLocaleName 返回当前用户区域名称（BCP-47 形式，如 zh-CN）。
        // 缓冲区长度取 LOCALE_NAME_MAX_LENGTH（85），返回值含结尾 0，失败返回 0。
        let mut buffer = vec![0u16; 85];
        let written =
            unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buffer) };
        if written <= 0 {
            return None;
        }
        let end = buffer
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(written as usize);
        let tag = String::from_utf16_lossy(&buffer[..end]).trim().to_string();
        if tag.is_empty() { None } else { Some(tag) }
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
