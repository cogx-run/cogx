//! Solo/Weblet 窗口外观脚本：把背景颜色与透明度转换为页面样式并在运行时实时更新。

use cogx_core::window_state::parse_hex_color;

/// 生成窗口外观 CSS：显式背景色优先；未设置背景色且插件非透明时补默认白底。
pub(super) fn build_css(
    opacity: f64,
    background_color: Option<&str>,
    transparent_default: bool,
) -> String {
    let mut rules: Vec<String> = Vec::new();
    if let Some(raw) = background_color
        && parse_hex_color(raw).is_some()
    {
        let normalized = raw.trim().to_ascii_uppercase();
        rules.push(format!(
            "html {{ background-color: {normalized} !important; }}"
        ));
    } else if background_color.is_none() && !transparent_default {
        rules.push(":where(html) { background-color: #FFFFFF; }".to_string());
    }
    if opacity.is_finite() && opacity < 0.999 {
        let clamped = opacity.clamp(0.0, 1.0);
        rules.push(format!("html {{ opacity: {clamped:.3} !important; }}"));
    }
    rules.join("\n")
}

/// 构造页面初始化脚本：文档就绪后写入外观样式，页面重载时自动恢复。
pub(super) fn initialization_script(css: &str) -> String {
    let literal = js_string_literal(css);
    format!(
        "(function () {{\n  var css = {literal};\n  function apply() {{\n    if (!document.head || !document.documentElement) {{ return false; }}\n    var style = document.getElementById(\"cogx-window-appearance\");\n    if (!style) {{\n      style = document.createElement(\"style\");\n      style.id = \"cogx-window-appearance\";\n      document.head.appendChild(style);\n    }}\n    style.textContent = css;\n    return true;\n  }}\n  if (!apply()) {{\n    document.addEventListener(\"DOMContentLoaded\", apply, {{ once: true }});\n  }}\n}})();"
    )
}

/// 构造运行时更新脚本：替换已注入的外观样式内容，拖动滑块时立即生效。
pub(super) fn apply_script(css: &str) -> String {
    let literal = js_string_literal(css);
    format!(
        "(function () {{\n  var css = {literal};\n  if (!document.head || !document.documentElement) {{ return; }}\n  var style = document.getElementById(\"cogx-window-appearance\");\n  if (!style) {{\n    style = document.createElement(\"style\");\n    style.id = \"cogx-window-appearance\";\n    document.head.appendChild(style);\n  }}\n  style.textContent = css;\n}})();"
    )
}

// 把 CSS 文本转成可嵌入 JS 的字符串字面量，并转义行分隔符。
fn js_string_literal(value: &str) -> String {
    let quoted = match serde_json::to_string(value) {
        Ok(text) => text,
        Err(_) => "\"\"".to_string(),
    };
    quoted
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::apply_script;
    use super::build_css;
    use super::initialization_script;

    // 覆盖：显式背景色与透明度都生成规则，颜色统一大写；清除颜色后保留透明度。
    #[test]
    fn builds_appearance_css_rules() {
        let css = build_css(0.5, Some("#a1b2c3"), true);
        assert!(css.contains("background-color: #A1B2C3 !important"));
        assert!(css.contains("opacity: 0.500 !important"));

        let cleared = build_css(0.8, None, true);
        assert!(!cleared.contains("background-color"));
        assert!(cleared.contains("opacity: 0.800 !important"));

        let full = build_css(1.0, None, false);
        assert!(full.contains(":where(html)"));
        assert!(!full.contains("opacity"));
    }

    // 覆盖：默认背景不覆盖透明插件，非法颜色被忽略。
    #[test]
    fn skips_default_background_for_transparent_or_invalid_color() {
        let transparent = build_css(1.0, None, true);
        assert_eq!(transparent, "");
        let invalid = build_css(1.0, Some("blue"), false);
        assert_eq!(invalid, "");
    }

    // 覆盖：初始化脚本与更新脚本包含样式节点与转义后的 CSS 字面量。
    #[test]
    fn builds_style_scripts() {
        let css = "html { background-color: #112233 !important; }";
        let init = initialization_script(css);
        assert!(init.contains("cogx-window-appearance"));
        assert!(init.contains("DOMContentLoaded"));
        assert!(init.contains("#112233"));
        let update = apply_script(css);
        assert!(update.contains("style.textContent = css"));
        assert!(!update.contains("DOMContentLoaded"));
    }
}
