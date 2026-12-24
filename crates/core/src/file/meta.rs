// 文件元数据判断：不跟随符号链接的真实目录检查，供备份与残留清理共用。

use cogx_fs as fs;
use std::path::Path;

/// 判断路径是否为真实目录（不跟随符号链接）。
pub fn is_real_directory(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(metadata) => metadata.is_dir(),
        Err(_) => false,
    }
}
