//! 用户可读文案：读取与前端共用的 `assets/i18n` 字典。
//!
//! 供系统原生提示、托盘菜单与窗口标题使用；开发期与前端保持同一份 JSON，
//! 发布构建随 `assets/` 一起内嵌，保证最早启动阶段的错误也能本地化。

use std::collections::HashMap;
use std::sync::OnceLock;

use cogx_core::contract::UiLanguage;
use serde_json::Value;

const ZH_CN_SOURCE: &str = include_str!("../../assets/i18n/zh-cn.json");
const EN_SOURCE: &str = include_str!("../../assets/i18n/en.json");

// 单语言字典：把嵌套 JSON 拍平成点分路径键。
struct Catalog {
    messages: HashMap<String, String>,
}

impl Catalog {
    // 解析字典；格式异常时保持空表，查键会回退到 key 本身。
    fn load(source: &str) -> Self {
        let mut messages = HashMap::new();
        if let Ok(value) = serde_json::from_str::<Value>(source) {
            flatten(&value, "", &mut messages);
        }
        Self { messages }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.messages.get(key).map(String::as_str)
    }
}

// 递归展开嵌套对象，只收集叶子字符串。
fn flatten(value: &Value, prefix: &str, output: &mut HashMap<String, String>) {
    match value {
        Value::Object(object) => {
            for (key, child) in object {
                let next = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(child, &next, output);
            }
        }
        Value::String(text) => {
            output.insert(prefix.to_string(), text.clone());
        }
        _ => {}
    }
}

// 取指定语言的字典，首次使用时解析并缓存。
fn catalog(language: UiLanguage) -> &'static Catalog {
    static ZH_CN: OnceLock<Catalog> = OnceLock::new();
    static EN: OnceLock<Catalog> = OnceLock::new();
    match language {
        UiLanguage::ZhCn => ZH_CN.get_or_init(|| Catalog::load(ZH_CN_SOURCE)),
        UiLanguage::En => EN.get_or_init(|| Catalog::load(EN_SOURCE)),
    }
}

/// 按指定语言查文案：当前语言缺键回退英文，仍缺则返回 key 本身。
pub fn text(language: UiLanguage, key: &str) -> String {
    if let Some(value) = catalog(language).get(key) {
        return value.to_string();
    }
    if language != UiLanguage::En
        && let Some(value) = catalog(UiLanguage::En).get(key)
    {
        return value.to_string();
    }
    key.to_string()
}

/// 查文案并替换 `{name}` 占位符。
pub fn text_with(language: UiLanguage, key: &str, params: &[(&str, &str)]) -> String {
    let mut output = text(language, key);
    for (name, value) in params {
        let placeholder = format!("{{{name}}}");
        output = output.replace(placeholder.as_str(), value);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::text;
    use super::text_with;
    use cogx_core::contract::UiLanguage;

    // 覆盖：中英文都能按点分路径取到文案，缺键回退 key 本身。
    #[test]
    fn reads_shared_messages_and_falls_back_to_key() {
        assert_eq!(text(UiLanguage::ZhCn, "labels.tray_quit"), "退出 CogX");
        assert_eq!(text(UiLanguage::En, "labels.tray_quit"), "Quit CogX");
        assert_eq!(text(UiLanguage::En, "missing.key"), "missing.key");
    }

    // 覆盖：占位符按参数替换，未知占位符保持原样。
    #[test]
    fn interpolates_params() {
        let zh = text_with(
            UiLanguage::ZhCn,
            "labels.tray_workspace_open",
            &[("name", "笔记")],
        );
        assert_eq!(zh, "笔记（已打开）");
        let en = text_with(
            UiLanguage::En,
            "renderer.crashedMessage",
            &[("detail", "gone")],
        );
        assert!(en.contains("gone"));
    }
}
