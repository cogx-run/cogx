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

/// 解析后的桌面入口：只读取 `[Desktop Entry]` 分组中的启动字段。
pub(super) struct DesktopEntry {
    pub name: String,
    pub exec: String,
    pub args: String,
    pub icon: Option<String>,
}

/// 解析 .desktop 文件内容，跳过隐藏项、非应用类型与无显示项。
pub(super) fn parse_desktop_entry(text: &str) -> Option<DesktopEntry> {
    let mut name = String::new();
    let mut exec = String::new();
    let mut icon: Option<String> = None;
    let mut entry_type = String::new();
    let mut hidden = false;
    let mut in_desktop_entry = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            // 只解析主分组 [Desktop Entry]，[Desktop Action ...] 等附加分组不参与启动配置。
            in_desktop_entry = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Name" if name.is_empty() => name = unescape_desktop_value(value),
            "Exec" => exec = value.to_string(),
            "Icon" if !value.is_empty() => icon = Some(value.to_string()),
            "Type" => entry_type = value.to_string(),
            "NoDisplay" if value.eq_ignore_ascii_case("true") => hidden = true,
            "Hidden" if value.eq_ignore_ascii_case("true") => hidden = true,
            _ => {}
        }
    }
    if hidden || name.is_empty() || exec.is_empty() {
        return None;
    }
    // Type 缺省按 Application 处理，链接与目录类型不进入程序启动器。
    if !entry_type.is_empty() && entry_type != "Application" {
        return None;
    }
    let tokens = split_desktop_exec(&exec);
    let (program_index, target) = find_exec_program(&tokens)?;
    let args = tokens[program_index + 1..].join(" ");
    Some(DesktopEntry {
        name,
        exec: target,
        args,
        icon,
    })
}

/// Linux 桌面入口的启动控制字段：TryExec 与桌面环境过滤列表。
#[cfg(all(unix, not(target_os = "macos")))]
pub(super) struct DesktopEntryControl {
    pub try_exec: Option<String>,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
}

/// 读取 Linux 桌面入口的启动控制字段；只解析 `[Desktop Entry]` 分组。
#[cfg(all(unix, not(target_os = "macos")))]
pub(super) fn parse_desktop_control(text: &str) -> DesktopEntryControl {
    let mut control = DesktopEntryControl {
        try_exec: None,
        only_show_in: Vec::new(),
        not_show_in: Vec::new(),
    };
    let mut in_desktop_entry = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_desktop_entry = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "TryExec" if !value.is_empty() => control.try_exec = Some(value.to_string()),
            "OnlyShowIn" => control.only_show_in = parse_desktop_list(value),
            "NotShowIn" => control.not_show_in = parse_desktop_list(value),
            _ => {}
        }
    }
    control
}

// 解析 Desktop Entry 的分号分隔列表（OnlyShowIn / NotShowIn），统一转大写便于比较。
#[cfg(all(unix, not(target_os = "macos")))]
fn parse_desktop_list(value: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    for part in value.split(';') {
        let trimmed = part.trim();
        if !trimmed.is_empty() {
            items.push(trimmed.to_ascii_uppercase());
        }
    }
    items
}

/// 判断桌面入口是否在当前桌面环境显示：`XDG_CURRENT_DESKTOP` 为空时不过滤。
#[cfg(all(unix, not(target_os = "macos")))]
pub(super) fn desktop_entry_visible(control: &DesktopEntryControl, current_desktop: &str) -> bool {
    let mut desktops: Vec<String> = Vec::new();
    for part in current_desktop.split(':') {
        let trimmed = part.trim();
        if !trimmed.is_empty() {
            desktops.push(trimmed.to_ascii_uppercase());
        }
    }
    if desktops.is_empty() {
        return true;
    }
    if !control.only_show_in.is_empty()
        && !control
            .only_show_in
            .iter()
            .any(|item| desktops.contains(item))
    {
        return false;
    }
    if control
        .not_show_in
        .iter()
        .any(|item| desktops.contains(item))
    {
        return false;
    }
    true
}

// 还原 Desktop Entry 字符串值中的转义序列（\s \n \t \r \\）。
fn unescape_desktop_value(value: &str) -> String {
    let mut output = String::new();
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            output.push(ch);
            continue;
        }
        match chars.next() {
            Some('s') => output.push(' '),
            Some('n') => output.push('\n'),
            Some('t') => output.push('\t'),
            Some('r') => output.push('\r'),
            Some('\\') => output.push('\\'),
            Some(other) => {
                output.push('\\');
                output.push(other);
            }
            None => output.push('\\'),
        }
    }
    output
}

// 按 Desktop Entry 规范的 Exec 语法拆分参数：支持双引号、引号内反斜杠转义与字段代码清理。
fn split_desktop_exec(exec: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    let mut chars = exec.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            match ch {
                '"' => in_quotes = false,
                '\\' => {
                    // 引号内只转义 " ` $ \，其余反斜杠保留原样。
                    if let Some(&next) = chars.peek() {
                        if matches!(next, '"' | '`' | '$' | '\\') {
                            current.push(next);
                            chars.next();
                        } else {
                            current.push('\\');
                        }
                    } else {
                        current.push('\\');
                    }
                }
                _ => current.push(ch),
            }
            continue;
        }
        match ch {
            '"' => {
                in_quotes = true;
                has_token = true;
            }
            ' ' | '\t' | '\n' => {
                if has_token {
                    push_desktop_token(&mut tokens, &current);
                    current.clear();
                    has_token = false;
                }
            }
            '\\' => {
                // 引号外的反斜杠转义下一个字符。
                if let Some(next) = chars.next() {
                    current.push(next);
                    has_token = true;
                }
            }
            _ => {
                current.push(ch);
                has_token = true;
            }
        }
    }
    if has_token {
        push_desktop_token(&mut tokens, &current);
    }
    tokens
}

// 清理单个参数里的字段代码后加入参数列表；清理后为空（纯 %U 等）则跳过。
fn push_desktop_token(tokens: &mut Vec<String>, raw: &str) {
    let cleaned = strip_desktop_field_codes(raw);
    if !cleaned.is_empty() {
        tokens.push(cleaned);
    }
}

// 移除字段代码（%f %F %u %U %d %D %n %N %i %c %k %v %m），%% 还原为字面 %。
fn strip_desktop_field_codes(token: &str) -> String {
    let mut output = String::new();
    let mut chars = token.chars();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            output.push(ch);
            continue;
        }
        match chars.next() {
            Some('%') => output.push('%'),
            Some(_) => {}
            None => output.push('%'),
        }
    }
    output
}

// 定位 Exec 真正启动的程序：跳过 env 前缀及其中的 KEY=VALUE 变量赋值。
fn find_exec_program(tokens: &[String]) -> Option<(usize, String)> {
    if tokens.is_empty() {
        return None;
    }
    let mut index = 0usize;
    if tokens[0] == "env" {
        index = 1;
        while index < tokens.len() && is_env_assignment(&tokens[index]) {
            index += 1;
        }
    }
    let program = tokens.get(index)?;
    Some((index, program.clone()))
}

// 判断 token 是否是 env 的 KEY=VALUE 变量赋值（变量名只含字母数字下划线）。
fn is_env_assignment(token: &str) -> bool {
    let Some((key, _)) = token.split_once('=') else {
        return false;
    };
    if key.is_empty() || key.contains('/') {
        return false;
    }
    key.chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// 从一行 VDF/ACF 文本中提取双引号包裹的值。
#[cfg(any(target_os = "windows", target_os = "macos", test))]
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
#[cfg(any(target_os = "windows", target_os = "macos", test))]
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
#[cfg(any(target_os = "windows", target_os = "macos", test))]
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
