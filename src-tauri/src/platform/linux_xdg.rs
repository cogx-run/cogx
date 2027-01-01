//! Linux 平台公共支撑：XDG Base Directory 路径解析与桌面入口 Exec 参数转义。
//!
//! 路径规则依据 freedesktop XDG Base Directory Specification：环境变量为空或未设置时使用规范默认值。

use std::path::PathBuf;

use super::paths::home_directory;

/// 读取 XDG 配置目录：优先 `$XDG_CONFIG_HOME`，缺省 `~/.config`。
pub(crate) fn config_home() -> Option<PathBuf> {
    env_or_home("XDG_CONFIG_HOME", ".config")
}

/// 读取 XDG 用户数据目录：优先 `$XDG_DATA_HOME`，缺省 `~/.local/share`。
pub(crate) fn data_home() -> Option<PathBuf> {
    env_or_home("XDG_DATA_HOME", ".local/share")
}

/// 读取 XDG 系统数据目录列表：`$XDG_DATA_DIRS` 冒号分隔，缺省 `/usr/local/share:/usr/share`。
pub(crate) fn data_dirs() -> Vec<PathBuf> {
    if let Ok(value) = std::env::var("XDG_DATA_DIRS") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            let mut dirs: Vec<PathBuf> = Vec::new();
            for part in trimmed.split(':') {
                let part = part.trim();
                if !part.is_empty() {
                    dirs.push(PathBuf::from(part));
                }
            }
            if !dirs.is_empty() {
                return dirs;
            }
        }
    }
    vec![
        PathBuf::from("/usr/local/share"),
        PathBuf::from("/usr/share"),
    ]
}

/// 按 Desktop Entry 规范给 Exec 值中的单个参数加双引号并转义保留字符（`"`、`` ` ``、`$`、`\`）。
pub(crate) fn quote_exec_argument(value: &str) -> String {
    let mut output = String::from("\"");
    for ch in value.chars() {
        if matches!(ch, '\\' | '"' | '`' | '$') {
            output.push('\\');
        }
        output.push(ch);
    }
    output.push('"');
    output
}

// 优先读取环境变量；为空或未设置时回退主目录下的规范默认子目录。
fn env_or_home(key: &str, fallback: &str) -> Option<PathBuf> {
    if let Ok(value) = std::env::var(key) {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    home_directory().map(|home| home.join(fallback))
}
