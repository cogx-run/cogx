//! 平台能力：用户主目录、全局保留区路径解析与外部程序路径规范化。业务层只拿路径，不关心环境变量差异。

use std::path::Path;
use std::path::PathBuf;

/// 去掉 Windows 扩展长度路径前缀（`\\?\` 与 `\\?\UNC\`），供外部程序接收与显示路径使用。
///
/// 工作区路径 canonicalize 后带 `\\?\` 前缀，直接传给终端/资源管理器会被显示成
/// `Microsoft.PowerShell.Core\FileSystem::\\?\D:\...` 之类的路径。
pub fn strip_verbatim(path: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
        path.to_path_buf()
    }
    #[cfg(not(target_os = "windows"))]
    {
        path.to_path_buf()
    }
}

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

/// 解析当前用户的下载目录：主目录下的 `Downloads`，取不到主目录时退回临时目录。
pub fn downloads_directory() -> PathBuf {
    match home_directory() {
        Some(directory) => directory.join("Downloads"),
        None => std::env::temp_dir().join("Downloads"),
    }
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
    use super::downloads_directory;
    use super::global_cogx_root;
    use super::strip_verbatim;
    use std::path::Path;

    /// 全局保留区始终落在 `.cogx_global` 目录下，与主目录能否解析无关。
    #[test]
    fn global_root_ends_with_reserved_directory() {
        assert!(global_cogx_root().ends_with(".cogx_global"));
    }

    /// 下载目录始终是主目录下的 `Downloads`（或临时目录兜底的同名子目录）。
    #[test]
    fn downloads_dir_ends_with_downloads() {
        assert!(downloads_directory().ends_with("Downloads"));
    }

    /// Windows 扩展长度路径前缀会被去掉，普通路径保持原样。
    #[test]
    fn strips_windows_verbatim_prefix() {
        #[cfg(target_os = "windows")]
        {
            assert_eq!(
                strip_verbatim(Path::new(r"\\?\D:\work\demo")).to_string_lossy(),
                r"D:\work\demo"
            );
            assert_eq!(
                strip_verbatim(Path::new(r"\\?\UNC\server\share\demo")).to_string_lossy(),
                r"\\server\share\demo"
            );
        }
        assert_eq!(
            strip_verbatim(Path::new("/tmp/demo")).to_string_lossy(),
            "/tmp/demo"
        );
    }
}
