//! 平台能力：启动器扫描、内置启动器、手动解析与外部启动。
//!
//! 系统差异（Windows 开始菜单/注册表/Steam、macOS 应用目录/Steam、Linux 桌面入口）收在子模块，
//! 业务层只使用统一的 `LauncherView` 与 `launch` 入口。

use std::path::Path;

use cogx_core::CogxError;
use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};
use tauri::AppHandle;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as imp;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as imp;

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod linux;
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use linux as imp;

/// 快捷方式解析结果：目标路径、附加参数与图标位置。
pub(super) struct ResolvedShortcut {
    /// 解析出的目标路径；解析失败时为空。
    pub target: String,
    /// 快捷方式自带的参数。
    pub args: String,
    /// 图标位置文本。
    pub icon: Option<String>,
}

/// 扫描当前系统可用的外部应用，返回未叠加用户覆盖的原始启动器列表。
pub fn scan_system() -> Vec<LauncherView> {
    imp::scan_system()
}

/// 内置启动器列表：文件管理器、终端与常见编辑器，跨平台统一标识。
pub fn builtin_launchers() -> Vec<LauncherView> {
    vec![
        builtin("explorer", "文件管理器", "explorer", true, Vec::new()),
        builtin(
            "vscode",
            "Visual Studio Code",
            "code",
            true,
            vec!["*".to_string()],
        ),
        builtin("cursor", "Cursor", "cursor", true, vec!["*".to_string()]),
        builtin(
            "obsidian",
            "Obsidian",
            "obsidian",
            true,
            vec![
                ".md".to_string(),
                ".markdown".to_string(),
                ".txt".to_string(),
                ".canvas".to_string(),
            ],
        ),
        builtin("terminal", "终端", "terminal", true, Vec::new()),
    ]
}

// 构造一条内置启动器记录。
fn builtin(
    launcher_id: &str,
    name: &str,
    target: &str,
    open_directory: bool,
    open_files: Vec<String>,
) -> LauncherView {
    LauncherView {
        launcher_id: launcher_id.to_string(),
        name: name.to_string(),
        icon: None,
        target: target.to_string(),
        args: String::new(),
        source: LauncherSource::Builtin,
        kind: LauncherKind::Builtin,
        open_directory,
        open_files,
        publisher: None,
        version: None,
        install_dir: None,
    }
}

/// 按名称与目标路径推断启动器能力：能否打开目录/工作区与可打开文件后缀。
pub fn infer_capabilities(name: &str, target: &str) -> (bool, Vec<String>) {
    let haystack = format!("{name} {target}").to_lowercase();
    let file_manager_terms = [
        "explorer.exe",
        "资源管理器",
        "文件管理器",
        "finder.app",
        "total commander",
        "directory opus",
        "dolphin",
        "nautilus",
    ];
    for term in file_manager_terms {
        if haystack.contains(term) {
            return (true, Vec::new());
        }
    }
    let code_terms = [
        "visual studio code",
        "vscode",
        "cursor",
        "sublime",
        "notepad",
        "jetbrains",
        "intellij",
        "pycharm",
        "webstorm",
        "goland",
        "zed",
        "atom",
        "neovim",
        "nvim",
        "vim",
        "emacs",
    ];
    for term in code_terms {
        if haystack.contains(term) {
            return (true, vec!["*".to_string()]);
        }
    }
    if haystack.contains("obsidian") {
        return (
            true,
            vec![
                ".md".to_string(),
                ".markdown".to_string(),
                ".txt".to_string(),
                ".canvas".to_string(),
            ],
        );
    }
    let terminal_terms = [
        "terminal",
        "终端",
        "powershell",
        "pwsh",
        "iterm",
        "alacritty",
        "wezterm",
        "konsole",
        "gnome-terminal",
    ];
    for term in terminal_terms {
        if haystack.contains(term) {
            return (true, Vec::new());
        }
    }
    let browser_terms = [
        "chrome",
        "chromium",
        "msedge",
        "microsoft edge",
        "firefox",
        "brave",
        "safari",
        "opera",
        "arc.exe",
    ];
    for term in browser_terms {
        if haystack.contains(term) {
            return (false, vec!["*".to_string()]);
        }
    }
    let image_terms = [
        "photos",
        "照片",
        "preview",
        "irfanview",
        "honeyview",
        "imageglass",
        "看图",
    ];
    for term in image_terms {
        if haystack.contains(term) {
            return (
                false,
                extensions(&[
                    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".svg", ".ico",
                ]),
            );
        }
    }
    let video_terms = [
        "vlc",
        "mpv",
        "potplayer",
        "iina",
        "media player",
        "quicktime",
    ];
    for term in video_terms {
        if haystack.contains(term) {
            return (
                false,
                extensions(&[
                    ".mp4", ".mkv", ".mov", ".avi", ".webm", ".mp3", ".flac", ".wav",
                ]),
            );
        }
    }
    let pdf_terms = ["acrobat", "pdf", "preview.app"];
    for term in pdf_terms {
        if haystack.contains(term) {
            return (false, extensions(&[".pdf"]));
        }
    }
    let archive_terms = ["7-zip", "winrar", "bandizip", "peazip", "winzip"];
    for term in archive_terms {
        if haystack.contains(term) {
            return (
                false,
                extensions(&[".zip", ".rar", ".7z", ".tar", ".gz", ".bz2", ".xz"]),
            );
        }
    }
    (false, Vec::new())
}

// 把字符串列表转成后缀向量，供推断表复用。
fn extensions(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

/// 解析手动添加的启动器路径：`.lnk`、`.exe`、`.app`、`.desktop` 或目录。
pub fn resolve_manual(path: &str, name: Option<&str>) -> anyhow::Result<LauncherView> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(CogxError::invalid_argument("launcher path must not be empty").into());
    }
    let path_ref = Path::new(trimmed);
    let metadata = cogx_fs::metadata(path_ref).map_err(|error| {
        CogxError::not_found(format!("launcher path is unavailable: {trimmed}: {error}"))
    })?;
    let extension = path_ref
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_lowercase();
    let kind: LauncherKind;
    let mut target = trimmed.to_string();
    let mut args = String::new();
    let mut icon: Option<String> = None;
    let mut default_name = file_stem_text(path_ref, trimmed);
    let mut install_dir: Option<String> = None;
    if metadata.is_dir() {
        if extension == "app" {
            kind = LauncherKind::App;
        } else {
            kind = LauncherKind::Directory;
            install_dir = Some(trimmed.to_string());
        }
    } else if extension == "lnk" {
        kind = LauncherKind::Lnk;
        let resolved = imp::resolve_lnk(path_ref);
        let resolved_target = resolved.target.trim().trim_matches('"').to_string();
        if resolved_target.is_empty() {
            return Err(CogxError::invalid_argument("shortcut target is empty").into());
        }
        target = resolved_target;
        args = resolved.args;
        icon = clean_icon(&resolved.icon.unwrap_or_default());
        let parent = Path::new(&target).parent();
        if let Some(parent) = parent {
            install_dir = Some(parent.to_string_lossy().to_string());
        }
    } else if extension == "desktop" {
        let text = cogx_fs::read_to_string(path_ref)?;
        let Some(entry) = parse_desktop_entry(&text) else {
            return Err(CogxError::invalid_argument("desktop entry is invalid").into());
        };
        kind = LauncherKind::Desktop;
        target = entry.exec;
        args = entry.args;
        icon = entry.icon;
        if !entry.name.is_empty() {
            default_name = entry.name;
        }
    } else if extension == "exe" || is_executable_file(path_ref) {
        kind = LauncherKind::Exe;
        let parent = path_ref.parent();
        if let Some(parent) = parent {
            install_dir = Some(parent.to_string_lossy().to_string());
        }
    } else {
        return Err(
            CogxError::invalid_argument(format!("unsupported launcher path: {trimmed}")).into(),
        );
    }
    let display_name = match name.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => value.to_string(),
        None => default_name,
    };
    let (open_directory, open_files) = infer_capabilities(&display_name, &target);
    let launcher_id = format!("manual.{}", stable_hash(&normalize_target_key(&target)));
    Ok(LauncherView {
        launcher_id,
        name: display_name,
        icon,
        target,
        args,
        source: LauncherSource::Manual,
        kind,
        open_directory,
        open_files,
        publisher: None,
        version: None,
        install_dir,
    })
}

// 判断 Unix 文件是否带可执行位；非 Unix 平台只看扩展名。
#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match cogx_fs::metadata(path) {
        Ok(metadata) => metadata.is_file() && metadata.permissions().mode() & 0o111 != 0,
        Err(_) => false,
    }
}

#[cfg(not(unix))]
fn is_executable_file(_path: &Path) -> bool {
    false
}

/// 用指定启动器打开目录或文件；内置项走原有系统应用入口，其余按目标类型启动。
pub fn launch(launcher: &LauncherView, path: &Path, app: Option<&AppHandle>) -> anyhow::Result<()> {
    if !path.exists() {
        return Err(
            CogxError::not_found(format!("path is unavailable: {}", path.display())).into(),
        );
    }
    if launcher.kind == LauncherKind::Builtin {
        return crate::platform::editor::launch_workspace_app(app, &launcher.launcher_id, path);
    }
    if launcher.kind == LauncherKind::Directory {
        return crate::platform::opener::open_directory(app, Path::new(&launcher.target));
    }
    if launcher.kind == LauncherKind::Uwp {
        return imp::launch_uwp(&launcher.target);
    }
    imp::launch_target(&launcher.target, launcher.kind, &launcher.args, path)
}

// 把参数模板与待打开路径拼成实际参数列表；支持 `{path}` 占位符。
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

// 按空白拆分命令行文本，双引号包裹的内容保留为一个参数。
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

// 路径比较键：统一小写、反斜杠转正斜杠并去掉尾部斜杠。
pub(crate) fn normalize_target_key(text: &str) -> String {
    let mut value = text
        .trim()
        .trim_matches('"')
        .replace('\\', "/")
        .to_lowercase();
    while value.len() > 1 && value.ends_with('/') {
        value.pop();
    }
    value
}

// 稳定 FNV-1a 64 位哈希，输出 16 位十六进制文本作为启动器标识后缀。
pub(super) fn stable_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

// 清理图标位置文本：去掉引号与 `,0` 图标序号后缀，空值归 None。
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

// 展开 Windows 风格 `%VAR%` 环境变量；未定义变量保持原样。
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

// 取路径的文件名或末级目录名，作为缺省显示名称。
fn file_stem_text(path: &Path, fallback: &str) -> String {
    if let Some(stem) = path.file_stem().and_then(|value| value.to_str())
        && !stem.trim().is_empty()
    {
        return stem.trim().to_string();
    }
    if let Some(name) = path.file_name().and_then(|value| value.to_str())
        && !name.trim().is_empty()
    {
        return name.trim().to_string();
    }
    fallback.to_string()
}

// 解析 .desktop 文本：返回名称、可执行命令与图标。
pub(super) struct DesktopEntry {
    pub name: String,
    pub exec: String,
    pub args: String,
    pub icon: Option<String>,
}

// 解析 .desktop 文件内容，跳过隐藏项与无显示项。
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

// 从一行 VDF/ACF 文本中提取双引号包裹的值。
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

// 解析 libraryfolders.vdf 中所有 `"path"` 条目。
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

// 解析 ACF 文件中指定键的字符串值（例如 name / installdir）。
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::build_launch_args;
    use super::clean_icon;
    use super::infer_capabilities;
    use super::normalize_target_key;
    use super::parse_acf_value;
    use super::parse_desktop_entry;
    use super::parse_vdf_paths;
    use super::split_command_line;
    use super::stable_hash;
    use std::path::Path;

    // 覆盖：参数模板支持引号与 `{path}` 占位符，缺省占位符时追加路径。
    #[test]
    fn builds_launch_args_from_template() {
        let path = Path::new("/tmp/a b.html");
        assert_eq!(
            build_launch_args("", path),
            vec!["/tmp/a b.html".to_string()]
        );
        assert_eq!(
            build_launch_args("--new-window \"{path}\"", path),
            vec!["--new-window".to_string(), "/tmp/a b.html".to_string()]
        );
        assert_eq!(
            build_launch_args("--flag", path),
            vec!["--flag".to_string(), "/tmp/a b.html".to_string()]
        );
        assert_eq!(
            split_command_line("a \"b c\" d"),
            vec!["a".to_string(), "b c".to_string(), "d".to_string()]
        );
    }

    // 覆盖：能力推断按应用名与路径关键词返回目录与文件后缀。
    #[test]
    fn infers_capabilities_by_keywords() {
        let (directory, files) = infer_capabilities("Visual Studio Code", "code.exe");
        assert!(directory);
        assert_eq!(files, vec!["*".to_string()]);
        let (directory, files) = infer_capabilities("Google Chrome", "chrome.exe");
        assert!(!directory);
        assert_eq!(files, vec!["*".to_string()]);
        let (directory, files) = infer_capabilities("文件资源管理器", "explorer.exe");
        assert!(directory);
        assert!(files.is_empty());
        let (directory, files) = infer_capabilities("Unknown App", "unknown.exe");
        assert!(!directory);
        assert!(files.is_empty());
    }

    // 覆盖：目标比较键归一化大小写与斜杠，哈希稳定且图标文本去掉序号。
    #[test]
    fn normalizes_keys_hashes_and_icons() {
        assert_eq!(
            normalize_target_key("C:\\Program Files\\App\\"),
            "c:/program files/app"
        );
        assert_eq!(stable_hash("abc"), stable_hash("abc"));
        assert_ne!(stable_hash("abc"), stable_hash("abd"));
        assert_eq!(
            clean_icon("\"C:\\x\\app.exe\",0"),
            Some("C:\\x\\app.exe".to_string())
        );
        assert_eq!(clean_icon("   "), None);
    }

    // 覆盖：VDF 路径、ACF 键值与桌面入口解析。
    #[test]
    fn parses_vdf_acf_and_desktop_entries() {
        let vdf = "\"libraryfolders\"\n{\n \"0\"\n {\n \"path\" \"C:\\\\Steam\"\n }\n \"1\"\n {\n \"path\" \"D:\\\\Games\\\\Steam\"\n }\n}";
        assert_eq!(
            parse_vdf_paths(vdf),
            vec!["C:\\Steam".to_string(), "D:\\Games\\Steam".to_string()]
        );
        let acf = "\"AppState\"\n{\n \"name\" \"Demo Game\"\n \"installdir\" \"DemoGame\"\n}";
        assert_eq!(parse_acf_value(acf, "name"), Some("Demo Game".to_string()));
        assert_eq!(
            parse_acf_value(acf, "installdir"),
            Some("DemoGame".to_string())
        );
        let desktop = "[Desktop Entry]\nName=Demo Editor\nExec=demo --open %F\nIcon=demo\n";
        let entry = parse_desktop_entry(desktop);
        match entry {
            Some(entry) => {
                assert_eq!(entry.name, "Demo Editor");
                assert_eq!(entry.exec, "demo");
                assert_eq!(entry.args, "--open");
            }
            None => panic!("desktop entry should parse"),
        }
        assert!(parse_desktop_entry("Name=Hidden\nExec=x\nNoDisplay=true\n").is_none());
    }
}
