//! 授权文件读写与判定：`auth/<plugin_id>.json` 是唯一真相。
//!
//! 规则：缺失或损坏按“未授权 + 默认配额 1024 MB”处理；授予/撤回先原子写盘成功再返回；
//! 运行中的插件由令牌表条目保存内存快照，未运行的插件不读、不驻留；
//! `workspace` 授权按目录集合生效，越界判定基于已解析真实路径。

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::AuthRecord;
use crate::contract::PluginId;
use crate::contract::WorkspaceGrants;
use crate::error::CogxError;
use crate::file::resolve_within_root;
use crate::file::validate_relative_path;
use crate::file::write_json_atomic;
use crate::workspace::COGX_DIR_NAME;

/// 权限被拒时引导插件跳转控制中心授权面板的地址。
pub const PERMISSION_ACTION_URL: &str = "cogx://settings/open?panel=permissions";

/// 每 MB 的字节数，用于把 `quota_mb` 换算成运行期字节数。
pub const BYTES_PER_MB: u64 = 1024 * 1024;

/// 工作区文件访问类型：`read` 覆盖 `list`/`read`，`write` 覆盖 `write`/`delete`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceAccess {
    Read,
    Write,
}

impl WorkspaceAccess {
    /// 解析 `read` / `write` 文本；其它值返回参数错误。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        match value {
            "read" => Ok(Self::Read),
            "write" => Ok(Self::Write),
            other => Err(CogxError::invalid_argument(format!(
                "unsupported workspace access: {other}"
            ))
            .into()),
        }
    }

    /// 日志与错误信息里使用的稳定文本。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }
}

/// 把 MB 配额换算成字节数，饱和处理避免溢出。
pub fn quota_mb_to_bytes(quota_mb: u32) -> u64 {
    u64::from(quota_mb).saturating_mul(BYTES_PER_MB)
}

/// 工作区授权服务：只做授权文件读写与路径判定，不在内存常驻整表。
pub struct PermissionService {
    /// 工作区根目录。
    workspace_root: PathBuf,
    /// 工作区根目录规范化后的路径，用于授权范围比较。
    canonical_root: PathBuf,
    /// `.cogx/auth/` 目录。
    auth_root: PathBuf,
}

impl PermissionService {
    /// 绑定工作区目录；不读取任何授权文件，授权按需在插件令牌准备时加载。
    pub fn new(workspace_root: &Path) -> Self {
        let canonical_root = match fs::canonicalize(workspace_root) {
            Ok(value) => value,
            Err(_) => workspace_root.to_path_buf(),
        };
        let auth_root = workspace_root.join(COGX_DIR_NAME).join("auth");
        Self {
            workspace_root: workspace_root.to_path_buf(),
            canonical_root,
            auth_root,
        }
    }

    /// 读取插件的授权记录；文件缺失、损坏或字段非法时按默认记录处理。
    pub fn read_record(&self, plugin_id: &PluginId) -> AuthRecord {
        let path = self.record_path(plugin_id);
        let raw = match fs::read_to_string(&path) {
            Ok(value) => value,
            Err(_) => return AuthRecord::default(),
        };
        match serde_json::from_str::<AuthRecord>(&raw) {
            Ok(value) => normalize_record(value).0,
            Err(_) => AuthRecord::default(),
        }
    }

    /// 授予或撤回单个网络主机；先原子写盘成功再返回最新记录。
    pub fn set_network(
        &self,
        plugin_id: &PluginId,
        host: &str,
        allowed: bool,
    ) -> anyhow::Result<AuthRecord> {
        let normalized = normalize_network_host(host)?;
        self.mutate(plugin_id, |record| {
            if allowed {
                if !record.network.contains(&normalized) {
                    record.network.push(normalized.clone());
                }
            } else {
                record.network.retain(|item| item != &normalized);
            }
            Ok(())
        })
    }

    /// 授予或撤回目录访问范围；`directory` 为空串或 `.` 表示工作区根目录。
    pub fn set_workspace_dir(
        &self,
        plugin_id: &PluginId,
        access: WorkspaceAccess,
        directory: &str,
        allowed: bool,
    ) -> anyhow::Result<AuthRecord> {
        let normalized = normalize_grant_dir(directory)?;
        self.mutate(plugin_id, |record| {
            let grants = match access {
                WorkspaceAccess::Read => &mut record.workspace.read,
                WorkspaceAccess::Write => &mut record.workspace.write,
            };
            if allowed {
                if !grants.contains(&normalized) {
                    grants.push(normalized.clone());
                }
            } else {
                grants.retain(|item| item != &normalized);
            }
            Ok(())
        })
    }

    /// 设置插件存储配额（MB）；先原子写盘成功再返回最新记录。
    pub fn set_quota_mb(&self, plugin_id: &PluginId, quota_mb: u32) -> anyhow::Result<AuthRecord> {
        if quota_mb == 0 {
            return Err(CogxError::invalid_argument("quota_mb must be greater than 0").into());
        }
        self.mutate(plugin_id, |record| {
            record.quota_mb = quota_mb;
            Ok(())
        })
    }

    /// 清除插件的授权记录：删除 `auth/<plugin_id>.json`；返回是否实际删除了文件。
    pub fn clear_record(&self, plugin_id: &PluginId) -> anyhow::Result<bool> {
        let path = self.record_path(plugin_id);
        match fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => {
                Err(CogxError::internal(format!("failed to remove auth record: {error}")).into())
            }
        }
    }

    /// 判断已解析的真实路径是否落在该操作类型已授权的目录范围内。
    ///
    /// 授权目录自身解析符号链接后与目标路径做前缀比较；根授权（空串）匹配整个工作区。
    pub fn allows_resolved_path(
        &self,
        record: &AuthRecord,
        access: WorkspaceAccess,
        resolved_path: &Path,
    ) -> bool {
        if !resolved_path.starts_with(&self.canonical_root) {
            return false;
        }
        let grants = match access {
            WorkspaceAccess::Read => &record.workspace.read,
            WorkspaceAccess::Write => &record.workspace.write,
        };
        for grant in grants {
            if grant.is_empty() {
                return true;
            }
            let grant_path = match resolve_within_root(&self.workspace_root, grant) {
                Ok(value) => value,
                Err(_) => continue,
            };
            if resolved_path == grant_path || resolved_path.starts_with(&grant_path) {
                return true;
            }
        }
        false
    }

    // 读取磁盘当前记录、应用修改并原子写回；以落盘成功为准。
    fn mutate<F>(&self, plugin_id: &PluginId, modify: F) -> anyhow::Result<AuthRecord>
    where
        F: FnOnce(&mut AuthRecord) -> anyhow::Result<()>,
    {
        let mut next = self.read_record(plugin_id);
        modify(&mut next)?;
        fs::create_dir_all(&self.auth_root).map_err(|error| {
            CogxError::internal(format!("failed to create auth directory: {error}"))
        })?;
        write_json_atomic(&self.record_path(plugin_id), &next)?;
        Ok(next)
    }

    // 授权记录文件路径：`auth/<plugin_id>.json`。
    fn record_path(&self, plugin_id: &PluginId) -> PathBuf {
        self.auth_root.join(format!("{}.json", plugin_id.as_str()))
    }
}

// 规整加载或设置时的授权记录：过滤非法主机/目录与重复项，非法配额回落默认值。
fn normalize_record(record: AuthRecord) -> (AuthRecord, usize) {
    let mut dropped: usize = 0;
    let mut network: Vec<String> = Vec::new();
    for host in record.network {
        match normalize_network_host(&host) {
            Ok(normalized) => {
                if !network.contains(&normalized) {
                    network.push(normalized);
                }
            }
            Err(_) => dropped += 1,
        }
    }
    let mut read: Vec<String> = Vec::new();
    for directory in record.workspace.read {
        match normalize_grant_dir(&directory) {
            Ok(normalized) => {
                if !read.contains(&normalized) {
                    read.push(normalized);
                }
            }
            Err(_) => dropped += 1,
        }
    }
    let mut write: Vec<String> = Vec::new();
    for directory in record.workspace.write {
        match normalize_grant_dir(&directory) {
            Ok(normalized) => {
                if !write.contains(&normalized) {
                    write.push(normalized);
                }
            }
            Err(_) => dropped += 1,
        }
    }
    let mut quota_mb = record.quota_mb;
    if quota_mb == 0 {
        quota_mb = AuthRecord::default().quota_mb;
        dropped += 1;
    }
    let normalized = AuthRecord {
        network,
        workspace: WorkspaceGrants { read, write },
        quota_mb,
    };
    (normalized, dropped)
}

// 规整网络主机名：去空白转小写并拒绝空串、路径/查询/认证符号与空白。
fn normalize_network_host(raw: &str) -> anyhow::Result<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return Err(CogxError::invalid_argument("network host must not be empty").into());
    }
    for ch in normalized.chars() {
        let code = ch as u32;
        let forbidden = code < 0x20
            || code == 0x7f
            || ch.is_whitespace()
            || matches!(ch, '/' | '\\' | '?' | '#' | '@' | ':');
        if forbidden {
            return Err(CogxError::invalid_argument(format!("invalid network host: {raw}")).into());
        }
    }
    Ok(normalized)
}

// 规整授权目录：空串或 `.` 表示工作区根，其余必须通过统一相对路径规则。
fn normalize_grant_dir(raw: &str) -> anyhow::Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == "./" {
        return Ok(String::new());
    }
    if trimmed.starts_with('/') {
        return Err(
            CogxError::invalid_argument("workspace grant directory must be relative").into(),
        );
    }
    let mut stripped = trimmed;
    while stripped.ends_with('/') && stripped.len() > 1 {
        stripped = &stripped[..stripped.len() - 1];
    }
    let validated = validate_relative_path(stripped)?;
    Ok(validated)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
