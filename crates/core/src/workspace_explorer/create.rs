//! 在工作区目录内新建空文件。

use std::io::ErrorKind;
use std::path::Path;

use cogx_fs as fs;

use crate::contract::WorkspaceFileEntry;
use crate::error::CogxError;
use crate::file::resolve_within_root;
use crate::file::validate_explorer_relative_path;

/// 在工作区目录内新建空文件，返回新建文件条目。
///
/// 路径按资源管理器规则校验（允许点开头的名字，拒绝空段、`.`、`..` 与非法字符）；
/// 父目录必须已经存在且是目录，目标已存在时拒绝；用 `create_new` 创建避免并发覆盖。
pub fn create_workspace_file(root: &Path, relative: &str) -> anyhow::Result<WorkspaceFileEntry> {
    let validated = validate_explorer_relative_path(relative)?;
    let canonical_root = fs::canonicalize(root).map_err(|error| {
        CogxError::internal(format!("failed to resolve workspace root: {error}"))
    })?;
    let resolved = resolve_within_root(&canonical_root, &validated)?;
    let parent = resolved
        .parent()
        .ok_or_else(|| CogxError::invalid_argument("workspace path has no parent directory"))?;
    match fs::metadata(parent) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(
                CogxError::invalid_argument("workspace parent path is not a directory").into(),
            );
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(CogxError::not_found("workspace parent directory not found").into());
        }
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to inspect workspace parent directory: {error}"
            ))
            .into());
        }
    }
    // 先显式判存在：Windows 的 CREATE_NEW 撞上已存在目录会返回 ACCESS_DENIED 而不是 AlreadyExists。
    if fs::symlink_metadata(&resolved).is_ok() {
        return Err(CogxError::invalid_argument("workspace path already exists").into());
    }
    let mut options = fs::open_options();
    options.write(true).create_new(true);
    match options.open(&resolved) {
        Ok(file) => drop(file),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            return Err(CogxError::invalid_argument("workspace path already exists").into());
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(CogxError::not_found("workspace parent directory not found").into());
        }
        Err(error) => {
            return Err(
                CogxError::internal(format!("failed to create workspace file: {error}")).into(),
            );
        }
    }
    let metadata = fs::metadata(&resolved).ok();
    let modified = metadata.as_ref().and_then(modified_millis);
    let name = validated
        .rsplit('/')
        .next()
        .unwrap_or(validated.as_str())
        .to_string();
    Ok(WorkspaceFileEntry {
        path: validated,
        name,
        is_directory: false,
        size: Some(0),
        modified,
    })
}

// 把文件修改时间转成 Unix 毫秒；读取失败返回 None，不影响创建结果。
fn modified_millis(metadata: &fs::Metadata) -> Option<i64> {
    let modified = metadata.modified().ok()?;
    let duration = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
}
