//! 文件层：CogX 所有磁盘 I/O 的统一出口。
//!
//! 本 crate 不依赖 Core、Tauri 或 Web 服务层。桌面端默认使用 [`StdFileStore`]；
//! 平台需要替换文件后端时在启动早期调用 [`install_store`] 注入一次，Core 的路径与布局规则保持不变。

use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::OnceLock;

pub use std::fs::DirEntry;
pub use std::fs::File;
pub use std::fs::FileType;
pub use std::fs::Metadata;
pub use std::fs::OpenOptions;
pub use std::fs::Permissions;
pub use std::fs::ReadDir;
pub use std::fs::create_dir;

#[cfg(unix)]
pub use std::os::unix::fs::symlink;

/// 文件 I/O 后端端口：只做实际读写，不承载业务规则。
pub trait FileStore: Send + Sync {
    /// 读取整个文件。
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    /// 按 UTF-8 读取整个文件。
    fn read_to_string(&self, path: &Path) -> io::Result<String>;
    /// 创建或截断文件并写入全部字节。
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// 创建或截断文件并返回可写句柄，供流式上传等场景分块写入。
    fn create_file(&self, path: &Path) -> io::Result<File>;
    /// 创建单层目录。
    fn create_dir(&self, path: &Path) -> io::Result<()>;
    /// 递归创建目录。
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
    /// 删除文件。
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    /// 递归删除目录。
    fn remove_dir_all(&self, path: &Path) -> io::Result<()>;
    /// 重命名或移动文件/目录。
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// 复制文件。
    fn copy(&self, from: &Path, to: &Path) -> io::Result<u64>;
    /// 读取元数据，跟随符号链接。
    fn metadata(&self, path: &Path) -> io::Result<Metadata>;
    /// 读取元数据，不跟随符号链接。
    fn symlink_metadata(&self, path: &Path) -> io::Result<Metadata>;
    /// 解析为规范绝对路径。
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf>;
    /// 读取目录项。
    fn read_dir(&self, path: &Path) -> io::Result<ReadDir>;
}

/// 桌面端标准文件后端：直接使用 `std::fs`。
#[derive(Debug, Default, Clone, Copy)]
pub struct StdFileStore;

impl FileStore for StdFileStore {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(path, bytes)
    }

    fn create_file(&self, path: &Path) -> io::Result<File> {
        std::fs::File::create(path)
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir(path)
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    fn remove_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir_all(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<u64> {
        std::fs::copy(from, to)
    }

    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        std::fs::metadata(path)
    }

    fn symlink_metadata(&self, path: &Path) -> io::Result<Metadata> {
        std::fs::symlink_metadata(path)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }

    fn read_dir(&self, path: &Path) -> io::Result<ReadDir> {
        std::fs::read_dir(path)
    }
}

/// 当前生效的平台文件后端；未安装时回退桌面标准实现。
static ACTIVE_STORE: OnceLock<Arc<dyn FileStore>> = OnceLock::new();

/// 安装平台文件后端；只能在首次 I/O 前调用一次，重复安装返回错误。
pub fn install_store(store: Arc<dyn FileStore>) -> Result<(), Arc<dyn FileStore>> {
    ACTIVE_STORE.set(store)
}

// 读取当前生效的文件后端；未安装时使用桌面标准实现。
fn active_store() -> &'static dyn FileStore {
    static DEFAULT_STORE: StdFileStore = StdFileStore;
    match ACTIVE_STORE.get() {
        Some(store) => store.as_ref(),
        None => &DEFAULT_STORE,
    }
}

/// 读取整个文件（默认桌面后端）。
pub fn read<P: AsRef<Path>>(path: P) -> io::Result<Vec<u8>> {
    active_store().read(path.as_ref())
}

/// 按 UTF-8 读取整个文件（默认桌面后端）。
pub fn read_to_string<P: AsRef<Path>>(path: P) -> io::Result<String> {
    active_store().read_to_string(path.as_ref())
}

/// 创建或截断文件并写入全部字节（默认桌面后端）。
pub fn write<P: AsRef<Path>, C: AsRef<[u8]>>(path: P, bytes: C) -> io::Result<()> {
    active_store().write(path.as_ref(), bytes.as_ref())
}

/// 创建或截断文件并返回可写句柄（默认桌面后端），供流式写入分块使用。
pub fn create_file<P: AsRef<Path>>(path: P) -> io::Result<File> {
    active_store().create_file(path.as_ref())
}

/// 递归创建目录（默认桌面后端）。
pub fn create_dir_all<P: AsRef<Path>>(path: P) -> io::Result<()> {
    active_store().create_dir_all(path.as_ref())
}

/// 删除文件（默认桌面后端）。
pub fn remove_file<P: AsRef<Path>>(path: P) -> io::Result<()> {
    active_store().remove_file(path.as_ref())
}

/// 递归删除目录（默认桌面后端）。
pub fn remove_dir_all<P: AsRef<Path>>(path: P) -> io::Result<()> {
    active_store().remove_dir_all(path.as_ref())
}

/// 重命名或移动文件/目录（默认桌面后端）。
pub fn rename<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> io::Result<()> {
    active_store().rename(from.as_ref(), to.as_ref())
}

/// 复制文件（默认桌面后端）。
pub fn copy<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> io::Result<u64> {
    active_store().copy(from.as_ref(), to.as_ref())
}

/// 读取元数据，跟随符号链接（默认桌面后端）。
pub fn metadata<P: AsRef<Path>>(path: P) -> io::Result<Metadata> {
    active_store().metadata(path.as_ref())
}

/// 读取元数据，不跟随符号链接（默认桌面后端）。
pub fn symlink_metadata<P: AsRef<Path>>(path: P) -> io::Result<Metadata> {
    active_store().symlink_metadata(path.as_ref())
}

/// 解析为规范绝对路径（默认桌面后端）。
pub fn canonicalize<P: AsRef<Path>>(path: P) -> io::Result<PathBuf> {
    active_store().canonicalize(path.as_ref())
}

/// 读取目录项（默认桌面后端）。
pub fn read_dir<P: AsRef<Path>>(path: P) -> io::Result<ReadDir> {
    active_store().read_dir(path.as_ref())
}

/// 打开文件用于读写（日志写入等需要追加/同步的场景）。
pub fn open_options() -> OpenOptions {
    OpenOptions::new()
}

/// 创建文件句柄类型别名，保持调用方无需直接依赖 `std::fs`。
pub type FileHandle = File;

/// 目录项类型别名。
pub type DirEntryHandle = DirEntry;
