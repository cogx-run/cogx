//! 工作区文件打开规则：后缀规范化、固定预览后缀、规则查询与按程序能力过滤的生效打开方式。

use crate::contract::FIXED_PREVIEW_EXTENSIONS;
use crate::contract::FileOpenPreferences;
use crate::contract::FileOpenRule;
use crate::contract::LauncherView;

/// 判断后缀是否为固定预览后缀。
pub fn is_fixed_preview_extension(extension: &str) -> bool {
    FIXED_PREVIEW_EXTENSIONS.contains(&extension)
}

/// 从文件路径提取小写后缀（带前导点）；无后缀返回 None。
pub fn extension_of_path(path: &str) -> Option<String> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let (stem, extension) = name.rsplit_once('.')?;
    if stem.is_empty() || extension.is_empty() {
        return None;
    }
    Some(format!(".{}", extension.to_lowercase()))
}

/// 查询指定后缀的规则；不存在返回 None。
pub fn rule_for_extension(
    preferences: &FileOpenPreferences,
    extension: Option<&str>,
) -> Option<FileOpenRule> {
    let extension = extension?;
    for rule in &preferences.rules {
        if rule.extension == extension {
            return Some(rule.clone());
        }
    }
    None
}

/// 判断启动器是否支持打开指定后缀的文件：`*` 表示任意文件；无后缀只接受 `*`。
pub fn launcher_opens_file(launcher: &LauncherView, extension: Option<&str>) -> bool {
    if launcher.open_files.is_empty() {
        return false;
    }
    if launcher.open_files.iter().any(|item| item == "*") {
        return true;
    }
    match extension {
        Some(value) => launcher.open_files.iter().any(|item| item == value),
        None => false,
    }
}

// 按标识在启动器列表里查找。
fn find_launcher<'list>(
    launchers: &'list [LauncherView],
    launcher_id: &str,
) -> Option<&'list LauncherView> {
    launchers
        .iter()
        .find(|launcher| launcher.launcher_id == launcher_id)
}

/// 计算指定文件后缀实际生效的打开方式：通用打开方式在前，后缀规则在后，去重保序，并按启动器能力过滤。
pub fn effective_openers(
    preferences: &FileOpenPreferences,
    extension: Option<&str>,
    launchers: &[LauncherView],
) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    let mut push_supported = |launcher_id: &String| {
        let Some(launcher) = find_launcher(launchers, launcher_id) else {
            return;
        };
        if !launcher_opens_file(launcher, extension) {
            return;
        }
        if !result.iter().any(|item| item == launcher_id) {
            result.push(launcher_id.clone());
        }
    };
    for id in &preferences.default_launchers {
        push_supported(id);
    }
    if let Some(rule) = rule_for_extension(preferences, extension) {
        for id in &rule.launchers {
            push_supported(id);
        }
    }
    result
}

/// 计算目录实际生效的打开方式：通用打开方式中可同时打开目录与文件的程序在前，目录打开方式在后，去重保序。
pub fn effective_directory_openers(
    preferences: &FileOpenPreferences,
    launchers: &[LauncherView],
) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    let mut push_directory = |launcher_id: &String, require_files: bool| {
        let Some(launcher) = find_launcher(launchers, launcher_id) else {
            return;
        };
        if !launcher.open_directory {
            return;
        }
        if require_files && launcher.open_files.is_empty() {
            return;
        }
        if !result.iter().any(|item| item == launcher_id) {
            result.push(launcher_id.clone());
        }
    };
    for id in &preferences.default_launchers {
        push_directory(id, true);
    }
    for id in &preferences.directory_launchers {
        push_directory(id, false);
    }
    result
}

/// 规范化文件打开规则：固定预览后缀强制存在并排在最前，自定义后缀去重规范化。
pub fn normalize_file_open_preferences(preferences: &FileOpenPreferences) -> FileOpenPreferences {
    let mut rules: Vec<FileOpenRule> = Vec::new();
    for fixed in FIXED_PREVIEW_EXTENSIONS {
        let mut launchers = Vec::new();
        for item in &preferences.rules {
            if normalize_extension(&item.extension).as_deref() == Some(*fixed) {
                launchers = normalize_launchers(&item.launchers);
                break;
            }
        }
        rules.push(FileOpenRule {
            extension: (*fixed).to_string(),
            fixed: true,
            preview: true,
            launchers,
        });
    }
    for item in &preferences.rules {
        let Some(extension) = normalize_extension(&item.extension) else {
            continue;
        };
        if is_fixed_preview_extension(&extension) {
            continue;
        }
        if rules.iter().any(|rule| rule.extension == extension) {
            continue;
        }
        rules.push(FileOpenRule {
            extension,
            fixed: false,
            preview: item.preview,
            launchers: normalize_launchers(&item.launchers),
        });
    }
    FileOpenPreferences {
        default_launchers: normalize_launchers(&preferences.default_launchers),
        directory_launchers: normalize_launchers(&preferences.directory_launchers),
        rules,
    }
}

// 规范化单个后缀：去空白、小写、补前导点，拒绝路径分隔符与通配符。
fn normalize_extension(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains(['/', '\\', ' ', '\t', '*', '?']) {
        return None;
    }
    let with_dot = if trimmed.starts_with('.') {
        trimmed
    } else {
        format!(".{trimmed}")
    };
    if with_dot == "." || with_dot.len() > 16 {
        return None;
    }
    Some(with_dot)
}

// 规范化启动器标识列表：去空白、去重并保持顺序。
fn normalize_launchers(values: &[String]) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for raw in values {
        let value = raw.trim();
        if value.is_empty() {
            continue;
        }
        if !result.iter().any(|item| item == value) {
            result.push(value.to_string());
        }
    }
    result
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::effective_directory_openers;
    use super::effective_openers;
    use super::extension_of_path;
    use super::is_fixed_preview_extension;
    use super::normalize_file_open_preferences;
    use super::rule_for_extension;
    use crate::contract::FileOpenPreferences;
    use crate::contract::FileOpenRule;
    use crate::contract::LauncherKind;
    use crate::contract::LauncherSource;
    use crate::contract::LauncherView;

    // 构造测试启动器：指定可打开目录与文件后缀能力。
    fn make_launcher(id: &str, open_directory: bool, open_files: &[&str]) -> LauncherView {
        LauncherView {
            launcher_id: id.to_string(),
            name: id.to_string(),
            icon: None,
            target: format!("/tmp/{id}"),
            args: String::new(),
            source: LauncherSource::Manual,
            kind: LauncherKind::Exe,
            open_directory,
            open_files: open_files.iter().map(|item| (*item).to_string()).collect(),
            publisher: None,
            version: None,
            install_dir: None,
        }
    }

    // 覆盖：从路径提取小写后缀，无后缀或隐藏文件名返回 None。
    #[test]
    fn extracts_lowercase_extension() {
        assert_eq!(
            extension_of_path("a/b/Index.HTML").as_deref(),
            Some(".html")
        );
        assert_eq!(extension_of_path("readme").as_deref(), None);
        assert_eq!(extension_of_path(".gitignore").as_deref(), None);
    }

    // 覆盖：规范化保留全部固定预览规则并置顶，自定义后缀去重且保留启动器配置。
    #[test]
    fn normalizes_rules_with_fixed_html_first() -> anyhow::Result<()> {
        let input = FileOpenPreferences {
            default_launchers: vec!["explorer".to_string(), " explorer ".to_string()],
            directory_launchers: vec!["nautilus".to_string(), " nautilus ".to_string()],
            rules: vec![
                FileOpenRule {
                    extension: "PDF".to_string(),
                    fixed: false,
                    preview: false,
                    launchers: vec!["a".to_string(), " a ".to_string(), "".to_string()],
                },
                FileOpenRule {
                    extension: ".html".to_string(),
                    fixed: false,
                    preview: false,
                    launchers: vec!["browser".to_string()],
                },
                FileOpenRule {
                    extension: ".pdf".to_string(),
                    fixed: false,
                    preview: true,
                    launchers: vec!["other".to_string()],
                },
                FileOpenRule {
                    extension: "../bad".to_string(),
                    fixed: false,
                    preview: false,
                    launchers: Vec::new(),
                },
            ],
        };
        let normalized = normalize_file_open_preferences(&input);
        let fixed_count = crate::contract::FIXED_PREVIEW_EXTENSIONS.len();
        assert_eq!(normalized.rules.len(), fixed_count + 1);
        assert_eq!(normalized.default_launchers, vec!["explorer".to_string()]);
        assert_eq!(normalized.directory_launchers, vec!["nautilus".to_string()]);
        assert_eq!(normalized.rules[0].extension, ".html");
        assert!(normalized.rules[0].fixed);
        assert!(normalized.rules[0].preview);
        assert_eq!(normalized.rules[0].launchers, vec!["browser".to_string()]);
        let htm = normalized
            .rules
            .iter()
            .find(|rule| rule.extension == ".htm")
            .ok_or_else(|| anyhow::anyhow!(".htm missing"))?;
        assert!(htm.fixed);
        assert!(htm.preview);
        let pdf = normalized
            .rules
            .iter()
            .find(|rule| rule.extension == ".pdf")
            .ok_or_else(|| anyhow::anyhow!(".pdf missing"))?;
        assert!(!pdf.fixed);
        assert!(!pdf.preview);
        assert_eq!(pdf.launchers, vec!["a".to_string()]);
        assert!(is_fixed_preview_extension(".png"));
        assert!(!is_fixed_preview_extension(".pdf"));
        assert_eq!(
            rule_for_extension(&normalized, Some(".pdf")).map(|rule| rule.extension),
            Some(".pdf".to_string())
        );
        assert!(rule_for_extension(&normalized, Some(".txt")).is_some());
        Ok(())
    }

    // 覆盖：生效打开方式合并通用打开方式与后缀规则、去重，并按启动器能力过滤。
    #[test]
    fn merges_default_and_rule_openers() {
        let launchers = vec![
            make_launcher("explorer", true, &["*"]),
            make_launcher("code", true, &["*"]),
            make_launcher("obsidian", false, &[".md"]),
            make_launcher("dironly", true, &[]),
        ];
        let preferences = FileOpenPreferences {
            default_launchers: vec![
                "explorer".to_string(),
                "code".to_string(),
                "obsidian".to_string(),
                "dironly".to_string(),
            ],
            directory_launchers: Vec::new(),
            rules: vec![FileOpenRule {
                extension: ".md".to_string(),
                fixed: true,
                preview: true,
                launchers: vec!["code".to_string(), "obsidian".to_string()],
            }],
        };
        assert_eq!(
            effective_openers(&preferences, Some(".md"), &launchers),
            vec![
                "explorer".to_string(),
                "code".to_string(),
                "obsidian".to_string()
            ]
        );
        // obsidian 只支持 .md，不出现在 .bin 的菜单里；dironly 不支持文件被过滤。
        assert_eq!(
            effective_openers(&preferences, Some(".bin"), &launchers),
            vec!["explorer".to_string(), "code".to_string()]
        );
        // 无后缀只接受通配程序。
        assert_eq!(
            effective_openers(&preferences, None, &launchers),
            vec!["explorer".to_string(), "code".to_string()]
        );
    }

    // 覆盖：目录生效打开方式 = 通用里可同时打开目录与文件的程序 + 目录打开方式，去重保序。
    #[test]
    fn merges_general_and_directory_openers() {
        let launchers = vec![
            make_launcher("explorer", true, &["*"]),
            make_launcher("code", true, &["*"]),
            make_launcher("dironly", true, &[]),
            make_launcher("fileonly", false, &["*"]),
            make_launcher("nautilus", true, &[]),
        ];
        let preferences = FileOpenPreferences {
            default_launchers: vec![
                "explorer".to_string(),
                "dironly".to_string(),
                "fileonly".to_string(),
            ],
            directory_launchers: vec!["explorer".to_string(), "nautilus".to_string()],
            rules: Vec::new(),
        };
        assert_eq!(
            effective_directory_openers(&preferences, &launchers),
            vec!["explorer".to_string(), "nautilus".to_string()]
        );
    }
}
