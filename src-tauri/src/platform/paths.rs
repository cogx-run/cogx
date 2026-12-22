//! 平台能力：用户主目录与全局保留区路径解析。业务层只拿路径，不关心环境变量差异。

use std::path::PathBuf;

/// 取当前用户主目录：优先 HOME，其次 USERPROFILE，都缺失时返回 None。
pub fn home_directory() -> Option<PathBuf> {
    let home = match std::env::var("HOME") {
        Ok(value) if !value.is_empty() => Some(value),
        _ => match std::env::var("USERPROFILE") {
            Ok(value) if !value.is_empty() => Some(value),
            _ => None,
        },
    };
    home.map(PathBuf::from)
}

/// 解析全局保留区目录：优先用户主目录下的 `.cogx_global`，取不到主目录时退回系统临时目录。
pub fn global_cogx_root() -> PathBuf {
    match home_directory() {
        Some(directory) => directory.join(".cogx_global"),
        None => std::env::temp_dir().join(".cogx_global"),
    }
}

#[cfg(test)]
mod tests {
    use super::global_cogx_root;

    /// 全局保留区始终落在 `.cogx_global` 目录下，与主目录能否解析无关。
    #[test]
    fn global_root_ends_with_reserved_directory() {
        assert!(global_cogx_root().ends_with(".cogx_global"));
    }
}
