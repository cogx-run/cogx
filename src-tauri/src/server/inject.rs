use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use lol_html::element;
use lol_html::html_content::ContentType;
use lol_html::HtmlRewriter;
use lol_html::Settings;

/// 插件页注入片段：引导数据在前，同源注入脚本在后。
pub fn build_plugin_injection(bootstrap_json: &str) -> String {
    format!(
        "<script id=\"cogx-bootstrap\" type=\"application/json\">{}</script><script src=\"/__cogxapi/inject.js\"></script>",
        escape_json_for_html(bootstrap_json)
    )
}

/// 宿主页只注入宿主令牌引导数据，不注入插件 `window.cogx` 脚本。
pub fn build_host_injection(bootstrap_json: &str) -> String {
    format!(
        "<script id=\"cogx-bootstrap\" type=\"application/json\">{}</script>",
        escape_json_for_html(bootstrap_json)
    )
}

/// 转义 JSON 里会破坏 `<script>` 的字符，同时保持 JSON 语义不变。
pub fn escape_json_for_html(json: &str) -> String {
    let mut output = String::with_capacity(json.len());
    for character in json.chars() {
        match character {
            '<' => output.push_str("\\u003c"),
            '>' => output.push_str("\\u003e"),
            '&' => output.push_str("\\u0026"),
            '\u{2028}' => output.push_str("\\u2028"),
            '\u{2029}' => output.push_str("\\u2029"),
            other => output.push(other),
        }
    }
    output
}

/// 用 lol-html 把注入片段插到 `</head>` 前；页面没有显式 head 时退回插到 body 开头。
pub fn inject_html(html: &[u8], injection: &str) -> anyhow::Result<Vec<u8>> {
    let injected = Arc::new(AtomicBool::new(false));
    let head_flag = injected.clone();
    let head_content = injection.to_string();
    let body_flag = injected.clone();
    let body_content = injection.to_string();
    let mut output: Vec<u8> = Vec::with_capacity(html.len() + injection.len());
    let mut rewriter = HtmlRewriter::new(
        Settings::new()
            .append_element_content_handler(element!("head", move |el| {
                el.append(&head_content, ContentType::Html);
                head_flag.store(true, Ordering::SeqCst);
                Ok(())
            }))
            .append_element_content_handler(element!("body", move |el| {
                if !body_flag.load(Ordering::SeqCst) {
                    el.prepend(&body_content, ContentType::Html);
                    body_flag.store(true, Ordering::SeqCst);
                }
                Ok(())
            })),
        |chunk: &[u8]| output.extend_from_slice(chunk),
    );
    rewriter.write(html)?;
    rewriter.end()?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::build_host_injection;
    use super::build_plugin_injection;
    use super::escape_json_for_html;
    use super::inject_html;

    #[test]
    fn injects_bootstrap_and_script_before_head_end() -> anyhow::Result<()> {
        let html = b"<!DOCTYPE html><html><head><title>pet</title></head><body>hi</body></html>";
        let injection = build_plugin_injection("{\"token\":\"abc\"}");
        let output = inject_html(html, &injection)?;
        let text = String::from_utf8(output)?;
        let bootstrap_index = text.find("cogx-bootstrap").unwrap_or(usize::MAX);
        let script_index = text.find("/__cogxapi/inject.js").unwrap_or(usize::MAX);
        let head_end = text.find("</head>").unwrap_or(usize::MAX);
        assert!(bootstrap_index < script_index);
        assert!(script_index < head_end);
        assert!(text.contains("{\"token\":\"abc\"}"));
        Ok(())
    }

    #[test]
    fn parser_is_not_tricked_by_head_text_inside_script() -> anyhow::Result<()> {
        let html = b"<html><head><script>var text = \"</head>\";</script></head><body></body></html>";
        let injection = build_host_injection("{\"role\":\"host\"}");
        let output = inject_html(html, &injection)?;
        let text = String::from_utf8(output)?;
        let bootstrap_index = text.find("cogx-bootstrap").unwrap_or(usize::MAX);
        let real_head_end = text.rfind("</head>").unwrap_or(0);
        assert!(bootstrap_index > text.find("var text").unwrap_or(0));
        assert!(bootstrap_index < real_head_end);
        Ok(())
    }

    #[test]
    fn injects_into_body_when_head_missing() -> anyhow::Result<()> {
        let html = b"<html><body><script>console.log(1)</script></body></html>";
        let injection = build_plugin_injection("{\"token\":\"abc\"}");
        let output = inject_html(html, &injection)?;
        let text = String::from_utf8(output)?;
        let bootstrap_index = text.find("cogx-bootstrap").unwrap_or(usize::MAX);
        let plugin_script_index = text.find("console.log(1)").unwrap_or(usize::MAX);
        assert!(bootstrap_index < plugin_script_index);
        Ok(())
    }

    #[test]
    fn escapes_script_breaking_characters() -> anyhow::Result<()> {
        let escaped = escape_json_for_html("{\"value\":\"</script><>&\"}");
        assert!(!escaped.contains("</script>"));
        assert!(escaped.contains("\\u003c/script\\u003e"));
        assert!(escaped.contains("\\u0026"));
        // 转义后仍是合法 JSON，解析后恢复原值
        let value: serde_json::Value = serde_json::from_str(&escaped)?;
        assert_eq!(value["value"], "</script><>&");
        Ok(())
    }
}
