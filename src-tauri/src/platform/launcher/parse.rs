//! 启动器解析辅助：命令行参数模板、路径哈希、图标文本与各平台清单解析。

use std::path::Path;

/// 把参数模板与待打开路径拼成实际参数列表；支持 `{path}` 占位符。
pub(super) fn build_launch_args(template: &str, path: &Path) -> Vec<String> {
    let path_text = path.to_string_lossy().to_string();
    let trimmed = template.trim();
    if trimmed.is_empty() {
        return vec![path_text];
    }
    let mut args: Vec<String> = Vec::new();
    let mut replaced = false;
    for token in split_command_line(trimmed) {
        if token.contains("{path}") {
            replaced = true;
            args.push(token.replace("{path}", &path_text));
        } else {
            args.push(token);
        }
    }
    if !replaced {
        args.push(path_text);
    }
    args
}

/// 拆分参数模板并替换 `{path}` 占位符（不自动追加路径），供 macOS 应用包启动使用。
#[cfg(target_os = "macos")]
pub(super) fn build_template_args(template: &str, path: &Path) -> Vec<String> {
    let path_text = path.to_string_lossy().to_string();
    let mut args: Vec<String> = Vec::new();
    for token in split_command_line(template.trim()) {
        args.push(token.replace("{path}", &path_text));
    }
    args
}

/// 按空白拆分命令行文本，双引号包裹的内容保留为一个参数。
pub(super) fn split_command_line(text: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    for ch in text.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
            has_token = true;
            continue;
        }
        if ch.is_whitespace() && !in_quotes {
            if has_token {
                tokens.push(current.clone());
                current.clear();
                has_token = false;
            }
            continue;
        }
        current.push(ch);
        has_token = true;
    }
    if has_token {
        tokens.push(current);
    }
    tokens
}

/// 稳定 FNV-1a 64 位哈希，输出 16 位十六进制文本作为启动器标识后缀。
pub(super) fn stable_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// 清理图标位置文本：去掉引号与 `,0` 图标序号后缀，空值归 None。
pub(super) fn clean_icon(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
    let without_index = match trimmed.rsplit_once(',') {
        Some((left, right)) if right.trim().chars().all(|ch| ch.is_ascii_digit()) => left,
        _ => trimmed,
    };
    let cleaned = without_index.trim().trim_matches('"');
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_string())
    }
}

/// 展开 Windows 风格 `%VAR%` 环境变量；未定义变量保持原样。
#[cfg(target_os = "windows")]
pub(super) fn expand_env_vars(raw: &str) -> String {
    let text = raw.trim().trim_matches('"');
    let mut output = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        output.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            output.push('%');
            output.push_str(after);
            return output;
        };
        let name = &after[..end];
        if let Ok(value) = std::env::var(name) {
            output.push_str(&value);
        } else {
            output.push('%');
            output.push_str(name);
            output.push('%');
        }
        rest = &after[end + 1..];
    }
    output.push_str(rest);
    output
}

/// 解析 .desktop 文本：返回名称、可执行命令与图标。
pub(super) struct DesktopEntry {
    pub name: String,
    pub exec: String,
    pub args: String,
    pub icon: Option<String>,
}

/// 解析 .desktop 文件内容，跳过隐藏项与无显示项。
pub(super) fn parse_desktop_entry(text: &str) -> Option<DesktopEntry> {
    let mut name = String::new();
    let mut exec = String::new();
    let mut icon: Option<String> = None;
    let mut hidden = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Name" if name.is_empty() => name = value.to_string(),
            "Exec" => exec = value.to_string(),
            "Icon" if !value.is_empty() => icon = Some(value.to_string()),
            "NoDisplay" if value.eq_ignore_ascii_case("true") => hidden = true,
            "Hidden" if value.eq_ignore_ascii_case("true") => hidden = true,
            _ => {}
        }
    }
    if hidden || name.is_empty() || exec.is_empty() {
        return None;
    }
    let tokens: Vec<String> = split_command_line(&exec)
        .into_iter()
        .filter(|token| !token.starts_with('%'))
        .collect();
    if tokens.is_empty() {
        return None;
    }
    let target = tokens[0].clone();
    let args = tokens[1..].join(" ");
    Some(DesktopEntry {
        name,
        exec: target,
        args,
        icon,
    })
}

/// 从一行 VDF/ACF 文本中提取双引号包裹的值。
pub(super) fn quoted_values(line: &str) -> Vec<String> {
    let mut values: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            if in_quotes {
                values.push(current.clone());
                current.clear();
            }
            in_quotes = !in_quotes;
            continue;
        }
        if in_quotes {
            current.push(ch);
        }
    }
    values
}

/// 解析 libraryfolders.vdf 中所有 `"path"` 条目。
pub(super) fn parse_vdf_paths(text: &str) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for line in text.lines() {
        let values = quoted_values(line);
        if values.len() >= 2 && values[0].eq_ignore_ascii_case("path") {
            let path = values[1].trim().to_string();
            if !path.is_empty() && !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

/// 解析 ACF 文件中指定键的字符串值（例如 name / installdir）。
pub(super) fn parse_acf_value(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let values = quoted_values(line);
        if values.len() >= 2 && values[0].eq_ignore_ascii_case(key) {
            let value = values[1].trim().to_string();
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

/// 读取文本文件；失败返回 None，供平台扫描容错使用。
pub(super) fn read_text_optional(path: &Path) -> Option<String> {
    cogx_fs::read_to_string(path).ok()
}
