//! 工作区用户文件服务：`read` / `write` / `list` / `delete`，全部经过授权判定与路径安全校验。
//!
//! 与插件存储的差异：根目录是工作区根、操作前按授权表判定、没有配额、删除走回收站软删。

use cogx_fs as fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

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
        if !base_path.is_empty() {
            let resolved = resolve_within_root(&canonical_root, &base_path)?;
            if !permissions.allows_resolved_path(auth, WorkspaceAccess::Read, &resolved) {
                return Err(permission_denied(WorkspaceAccess::Read));
            }
        }
        // 未授权条目等于不存在：根目录下列表也只露出已授权的路径。
        crate::storage::list_entries(
            &canonical_root,
            &base_path,
            MAX_STORAGE_LIST_ENTRIES,
            &|child_path, _| {
                permissions.allows_resolved_path(auth, WorkspaceAccess::Read, child_path)
            },
        )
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

    /// 列出授权文件树的直接子项：跳过点开头项与符号链接，目录在前按名称升序。
    pub fn list_grant_entries(
        &self,
        path: &str,
    ) -> anyhow::Result<Vec<crate::contract::WorkspaceFileEntry>> {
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
                    "failed to list workspace entries: {error}"
                ))
                .into());
            }
        };
        let mut items: Vec<crate::contract::WorkspaceFileEntry> = Vec::new();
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
            let relative = if base_path.is_empty() {
                file_name.clone()
            } else {
                format!("{base_path}/{file_name}")
            };
            items.push(crate::contract::WorkspaceFileEntry {
                path: relative,
                name: file_name,
                is_directory: file_type.is_dir(),
                size: None,
                modified: None,
            });
        }
        items.sort_by(|left, right| {
            right
                .is_directory
                .cmp(&left.is_directory)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.name.cmp(&right.name))
        });
        Ok(items)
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
