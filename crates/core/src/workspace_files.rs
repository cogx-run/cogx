//! 工作区用户文件服务：`read` / `write` / `list` / `delete`，全部经过授权判定与路径安全校验。
//!
//! 与插件存储的差异：根目录是工作区根、操作前按授权表判定、没有配额、删除走回收站软删。

use cogx_fs as fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use crate::contract::AuthRecord;
use crate::contract::ErrorCode;
use crate::error::CogxError;
use crate::file::AtomicFileWriter;
use crate::file::is_hidden_name;
use crate::file::join_relative_path;
use crate::file::resolve_within_root;
use crate::file::validate_relative_path;
use crate::permission::PermissionService;
use crate::permission::WorkspaceAccess;
use crate::storage::MAX_STORAGE_FILE_BYTES;
use crate::storage::MAX_STORAGE_LIST_ENTRIES;
use crate::storage::StorageEntry;
use crate::trash::TrashService;

/// 工作区文件服务：围绕一个工作区根目录执行用户文件的读写列删。
pub struct WorkspaceFiles {
    /// 工作区根目录。
    root: PathBuf,
    /// 按目标路径串行化的原子写入器，保证同一文件的并发写按到达顺序覆盖。
    writer: AtomicFileWriter,
}

impl WorkspaceFiles {
    /// 绑定一个工作区根目录；根目录由调用方保证存在。
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            writer: AtomicFileWriter::new(),
        }
    }

    /// 读取用户文件原始字节；未授权返回 `PERMISSION_DENIED`，不存在返回 `NOT_FOUND`。
    pub fn read(
        &self,
        permissions: &PermissionService,
        auth: &AuthRecord,
        path: &str,
    ) -> anyhow::Result<Vec<u8>> {
        let validated = validate_relative_path(path)?;
        let resolved = resolve_within_root(&self.root, &validated)?;
        if !permissions.allows_resolved_path(auth, WorkspaceAccess::Read, &resolved) {
            return Err(permission_denied(WorkspaceAccess::Read));
        }
        let metadata = match fs::metadata(&resolved) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(CogxError::not_found("workspace file not found").into());
            }
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect workspace file: {error}"
                ))
                .into());
            }
        };
        if !metadata.is_file() {
            return Err(CogxError::invalid_argument("workspace path is not a file").into());
        }
        fs::read(&resolved).map_err(|error| {
            if error.kind() == ErrorKind::NotFound {
                CogxError::not_found("workspace file not found").into()
            } else {
                CogxError::internal(format!("failed to read workspace file: {error}")).into()
            }
        })
    }

    /// 写入用户文件原始字节；父目录自动创建、原子替换，无配额但受单文件 32 MB 上限约束。
    ///
    /// 同一路径的并发写经 `AtomicFileWriter` 串行化，后到的覆盖先到的；不同路径互不阻塞。
    pub fn write(
        &self,
        permissions: &PermissionService,
        auth: &AuthRecord,
        path: &str,
        bytes: &[u8],
    ) -> anyhow::Result<()> {
        let validated = validate_relative_path(path)?;
        if bytes.len() as u64 > MAX_STORAGE_FILE_BYTES {
            return Err(CogxError::too_large("workspace file exceeds 32 MB").into());
        }
        let resolved = resolve_within_root(&self.root, &validated)?;
        if !permissions.allows_resolved_path(auth, WorkspaceAccess::Write, &resolved) {
            return Err(permission_denied(WorkspaceAccess::Write));
        }
        match fs::metadata(&resolved) {
            Ok(metadata) => {
                if metadata.is_dir() {
                    return Err(CogxError::invalid_argument("workspace path is a directory").into());
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect workspace path: {error}"
                ))
                .into());
            }
        }
        if let Some(parent) = resolved.parent()
            && let Err(error) = fs::create_dir_all(parent)
        {
            return Err(CogxError::internal(format!(
                "failed to create workspace directory: {error}"
            ))
            .into());
        }
        self.writer.write(&resolved, bytes)
    }

    /// 当前按路径写锁的条目数；供测试确认并发写完成后锁表会被回收。
    #[cfg(test)]
    pub(crate) fn tracked_write_locks(&self) -> usize {
        self.writer.tracked_lock_count()
    }

    /// 单层列目录：条目按名称升序，只返回已授权 read 范围的条目，超过 5000 条截断。
    pub fn list(
        &self,
        permissions: &PermissionService,
        auth: &AuthRecord,
        path: &str,
    ) -> anyhow::Result<(Vec<StorageEntry>, bool)> {
        let base_path = if path.is_empty() {
            String::new()
        } else {
            validate_relative_path(path)?
        };
        let canonical_root = fs::canonicalize(&self.root).map_err(|error| {
            CogxError::internal(format!("failed to resolve workspace root: {error}"))
        })?;
        let target = if base_path.is_empty() {
            canonical_root
        } else {
            let resolved = resolve_within_root(&self.root, &base_path)?;
            if !permissions.allows_resolved_path(auth, WorkspaceAccess::Read, &resolved) {
                return Err(permission_denied(WorkspaceAccess::Read));
            }
            match fs::symlink_metadata(&resolved) {
                Ok(metadata) => {
                    if metadata.file_type().is_symlink() {
                        return Ok((Vec::new(), false));
                    }
                    if !metadata.is_dir() {
                        return Err(CogxError::invalid_argument(
                            "workspace list target is not a directory",
                        )
                        .into());
                    }
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    return Ok((Vec::new(), false));
                }
                Err(error) => {
                    return Err(CogxError::internal(format!(
                        "failed to inspect workspace list target: {error}"
                    ))
                    .into());
                }
            }
            resolved
        };
        let entries = match fs::read_dir(&target) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok((Vec::new(), false)),
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to list workspace directory: {error}"
                ))
                .into());
            }
        };
        let mut items: Vec<StorageEntry> = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(value) => value,
                Err(_) => continue,
            };
            let file_name = match entry.file_name().into_string() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if is_hidden_name(&file_name) {
                continue;
            }
            let file_type = match entry.file_type() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if file_type.is_symlink() {
                continue;
            }
            let child_path = join_child(&target, &file_name);
            // 未授权条目等于不存在：根目录下列表也只露出已授权的路径。
            if !permissions.allows_resolved_path(auth, WorkspaceAccess::Read, &child_path) {
                continue;
            }
            let entry_path = if base_path.is_empty() {
                file_name
            } else {
                format!("{base_path}/{file_name}")
            };
            if file_type.is_dir() {
                items.push(StorageEntry {
                    path: entry_path,
                    is_directory: true,
                    size: None,
                    modified: None,
                });
            } else if file_type.is_file() {
                let metadata = entry.metadata().ok();
                let size = metadata.as_ref().map(|value| value.len());
                let modified = metadata
                    .and_then(|value| value.modified().ok())
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX));
                items.push(StorageEntry {
                    path: entry_path,
                    is_directory: false,
                    size,
                    modified,
                });
            }
        }
        items.sort_by(|left, right| left.path.cmp(&right.path));
        let truncated = items.len() > MAX_STORAGE_LIST_ENTRIES;
        items.truncate(MAX_STORAGE_LIST_ENTRIES);
        Ok((items, truncated))
    }

    /// 软删除用户文件或目录到回收站；未授权拒绝，不存在视为成功（与 storage.delete 一致）。
    pub fn delete(
        &self,
        permissions: &PermissionService,
        auth: &AuthRecord,
        path: &str,
        trash: &TrashService,
        now_ms: i64,
    ) -> anyhow::Result<()> {
        let validated = validate_relative_path(path)?;
        let resolved = resolve_within_root(&self.root, &validated)?;
        if !permissions.allows_resolved_path(auth, WorkspaceAccess::Write, &resolved) {
            return Err(permission_denied(WorkspaceAccess::Write));
        }
        let literal = join_relative_path(&self.root, &validated);
        match fs::symlink_metadata(&literal) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(
                        CogxError::invalid_argument("symlink cannot be moved into trash").into(),
                    );
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect workspace delete target: {error}"
                ))
                .into());
            }
        }
        trash.soft_delete(&validated, now_ms)?;
        Ok(())
    }

    /// 列出指定目录的直接子目录（相对工作区根的路径），跳过隐藏项与符号链接，按路径排序。
    pub fn list_directories(&self, path: &str) -> anyhow::Result<Vec<String>> {
        let base_path = if path.is_empty() {
            String::new()
        } else {
            validate_relative_path(path)?
        };
        let target = if base_path.is_empty() {
            self.root.clone()
        } else {
            resolve_within_root(&self.root, &base_path)?
        };
        let entries = match fs::read_dir(&target) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to list workspace directories: {error}"
                ))
                .into());
            }
        };
        let mut dirs: Vec<String> = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(value) => value,
                Err(_) => continue,
            };
            let file_name = match entry.file_name().into_string() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if is_hidden_name(&file_name) {
                continue;
            }
            let file_type = match entry.file_type() {
                Ok(value) => value,
                Err(_) => continue,
            };
            // DirEntry::file_type 不跟随符号链接，符号链接不会进入结果。
            if !file_type.is_dir() {
                continue;
            }
            let relative = if base_path.is_empty() {
                file_name
            } else {
                format!("{base_path}/{file_name}")
            };
            dirs.push(relative);
        }
        dirs.sort();
        Ok(dirs)
    }
}

// 构造权限拒绝错误；分发明细由 dispatch 层统一记录审计日志，不携带跳转地址。
fn permission_denied(access: WorkspaceAccess) -> anyhow::Error {
    CogxError::new(
        ErrorCode::PermissionDenied,
        format!("workspace {} permission denied", access.as_str()),
    )
    .into()
}

// 拼接目录下的直接子项路径，用于授权范围判定。
fn join_child(directory: &Path, name: &str) -> PathBuf {
    directory.join(name)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
