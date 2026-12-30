use cogx_fs as fs;
use std::io::ErrorKind;
use std::path::Component;
use std::path::Path;

use crate::contract::DockConfig;
use crate::contract::MainWindowState;
use crate::contract::WorkspaceMeta;
use crate::contract::WorkspacePreferences;
use crate::error::CogxError;
use crate::file::is_hidden_name;
use crate::file::json_pretty_bytes;
use crate::file::write_atomic;

/// 工作区专属目录名：工作区靠它判定。
pub const COGX_DIR_NAME: &str = ".cogx";

/// 全局工作区登记表文件名，位于 `~/.cogx_global/` 下。
pub const WORKSPACES_FILE_NAME: &str = "workspaces.json";

/// 工作区根目录下推荐的 `.gitignore` 内容。
///
/// 只忽略回收站与备份，`storage/` 留不留由用户决定；临时缓存不进工作区。
pub const RECOMMENDED_GITIGNORE: &str = "# CogX trash and backups; whether to ignore storage is up to you\n.cogx/trash/\n.cogx/backups/\n";

/// `.cogx/` 下的标准子目录。
pub const WORKSPACE_SUBDIRS: [&str; 8] = [
    "plugins", "themes", "storage", "config", "auth", "state", "trash", "backups",
];

/// `.cogx/` 下的元数据文件名。
const WORKSPACE_META_FILE: &str = "workspace.json";
/// `.cogx/` 下的插件登记文件名。
const PLUGINS_FILE: &str = "plugins.json";
/// `.cogx/` 下的预设文件名。
const PRESETS_FILE: &str = "presets.json";
/// `.cogx/` 下的程序坞配置文件名。
const DOCK_FILE: &str = "dock.json";
/// 工作区根目录的忽略规则文件名。
const GITIGNORE_FILE: &str = ".gitignore";

/// `.cogx/` 目录布局初始化的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceLayoutOutcome {
    /// `.cogx/` 原本不存在，本次新建了默认结构。
    Created,
    /// `.cogx/` 原本已存在，仅补齐缺失的默认目录与登记文件。
    Existing,
}

/// 判断路径中是否存在以 `.` 开头的目录段（根前缀与盘符除外）。
pub fn has_hidden_component(path: &Path) -> bool {
    for component in path.components() {
        if let Component::Normal(value) = component {
            let text = value.to_string_lossy();
            if is_hidden_name(text.as_ref()) {
                return true;
            }
        }
    }
    false
}

/// 文件缺失时写入默认内容；已存在一个字不动。
fn write_if_missing(path: &Path, bytes: &[u8]) -> anyhow::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            write_atomic(path, bytes)?;
            Ok(true)
        }
        Err(error) => Err(CogxError::internal(format!(
            "failed to inspect {}: {error}",
            path.display()
        ))
        .into()),
    }
}

/// 确保工作区的 `.cogx/` 默认目录结构与三个登记文件存在。
///
/// 规则：
/// - 工作区目录必须已存在且是目录；
/// - `.cogx/` 缺失时重建默认结构，已有文件一律不覆盖；
/// - 仅登记工作区（`write_gitignore = true`）且根目录没有 `.gitignore` 时写入推荐内容。
pub fn ensure_workspace_layout(
    workspace_root: &Path,
    now_ms: i64,
    write_gitignore: bool,
) -> anyhow::Result<WorkspaceLayoutOutcome> {
    let root_metadata = match fs::metadata(workspace_root) {
        Ok(value) => value,
        Err(error) => {
            return Err(CogxError::not_found(format!(
                "workspace directory is unavailable: {} ({error})",
                workspace_root.display()
            ))
            .into());
        }
    };
    if !root_metadata.is_dir() {
        return Err(CogxError::invalid_argument(format!(
            "workspace path is not a directory: {}",
            workspace_root.display()
        ))
        .into());
    }
    let cogx_dir = workspace_root.join(COGX_DIR_NAME);
    let existed = match fs::symlink_metadata(&cogx_dir) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(CogxError::invalid_argument(format!(
                    "workspace metadata directory must not be a symlink: {}",
                    cogx_dir.display()
                ))
                .into());
            }
            if !metadata.is_dir() {
                return Err(CogxError::invalid_argument(format!(
                    "workspace metadata path is not a directory: {}",
                    cogx_dir.display()
                ))
                .into());
            }
            true
        }
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to inspect workspace metadata directory: {error}"
            ))
            .into());
        }
    };
    fs::create_dir_all(&cogx_dir).map_err(|error| {
        CogxError::internal(format!(
            "failed to create workspace metadata directory {}: {error}",
            cogx_dir.display()
        ))
    })?;
    for subdir in WORKSPACE_SUBDIRS {
        let target = cogx_dir.join(subdir);
        fs::create_dir_all(&target).map_err(|error| {
            CogxError::internal(format!(
                "failed to create workspace directory {}: {error}",
                target.display()
            ))
        })?;
    }
    let meta = WorkspaceMeta {
        created_at: now_ms,
        preferences: WorkspacePreferences::default(),
        main_window: None,
        tabs: Vec::new(),
        dock_window: None,
    };
    let meta_payload = json_pretty_bytes(&meta)?;
    write_if_missing(&cogx_dir.join(WORKSPACE_META_FILE), &meta_payload)?;
    write_if_missing(&cogx_dir.join(PLUGINS_FILE), b"[]\n")?;
    write_if_missing(&cogx_dir.join(PRESETS_FILE), b"[]\n")?;
    let dock_payload = json_pretty_bytes(&DockConfig::default())?;
    write_if_missing(&cogx_dir.join(DOCK_FILE), &dock_payload)?;
    if write_gitignore {
        write_if_missing(
            &workspace_root.join(GITIGNORE_FILE),
            RECOMMENDED_GITIGNORE.as_bytes(),
        )?;
    }
    if existed {
        return Ok(WorkspaceLayoutOutcome::Existing);
    }
    Ok(WorkspaceLayoutOutcome::Created)
}

/// 读取工作区元数据；文件缺失或损坏时返回默认值。
pub fn read_workspace_meta(workspace_root: &Path) -> WorkspaceMeta {
    let path = workspace_root.join(COGX_DIR_NAME).join(WORKSPACE_META_FILE);
    let Ok(raw) = fs::read(path) else {
        return WorkspaceMeta::default();
    };
    let mut meta = serde_json::from_slice::<WorkspaceMeta>(&raw).unwrap_or_default();
    meta.preferences.file_open =
        crate::file_open::normalize_file_open_preferences(&meta.preferences.file_open);
    meta
}

/// 原子写回工作区元数据，保留调用方给出的全部字段。
pub fn write_workspace_meta(workspace_root: &Path, meta: &WorkspaceMeta) -> anyhow::Result<()> {
    let dir = workspace_root.join(COGX_DIR_NAME);
    fs::create_dir_all(&dir).map_err(|error| {
        CogxError::internal(format!(
            "failed to create workspace metadata directory {}: {error}",
            dir.display()
        ))
    })?;
    let payload = json_pretty_bytes(meta)?;
    write_atomic(&dir.join(WORKSPACE_META_FILE), &payload)?;
    Ok(())
}

/// 更新主窗位置尺寸记录；读取现有元数据并保留主题色、偏好与创建时间。
pub fn update_main_window_state(
    workspace_root: &Path,
    state: MainWindowState,
) -> anyhow::Result<()> {
    let mut meta = read_workspace_meta(workspace_root);
    meta.main_window = Some(state);
    write_workspace_meta(workspace_root, &meta)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
