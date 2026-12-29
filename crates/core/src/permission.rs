//! 授权文件读写与判定：`auth/<plugin_id>.json` 是唯一真相。
//!
//! 规则：缺失或损坏按“未授权 + 默认配额 1024 MB”处理；授予/撤回先原子写盘成功再返回；
//! 运行中的插件由令牌表条目保存内存快照，未运行的插件不读、不驻留；
//! `workspace` 授权按目录集合生效，越界判定基于已解析真实路径。

use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::contract::AuthRecord;
use crate::contract::PermissionRecordView;
use crate::contract::PluginId;
use crate::contract::WorkspaceGrants;
use crate::error::CogxError;
use crate::file::resolve_within_root;
use crate::file::validate_relative_path;
use crate::file::write_json_atomic;
use crate::lock_recover;
use crate::workspace::COGX_DIR_NAME;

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

/// 工作区授权服务：维护授权文件、CSP 放宽项与路径判定，不在内存常驻整表。
pub struct PermissionService {
    /// 工作区根目录。
    workspace_root: PathBuf,
    /// 工作区根目录规范化后的路径，用于授权范围比较。
    canonical_root: PathBuf,
    /// `.cogx/auth/` 目录。
    auth_root: PathBuf,
    /// 单进程内串行化同一工作区的授权读改写，避免并发覆盖。
    mutation_lock: Mutex<()>,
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
            mutation_lock: Mutex::new(()),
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
            Ok(value) => normalize_record(value),
            Err(_) => AuthRecord::default(),
        }
    }

    /// 列出全部已落盘授权记录；文件名即插件标识，非法文件名跳过。
    pub fn list_records(&self) -> Vec<PermissionRecordView> {
        let entries = match fs::read_dir(&self.auth_root) {
            Ok(value) => value,
            Err(_) => return Vec::new(),
        };
        let mut result: Vec<PermissionRecordView> = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(value) => value,
                Err(_) => continue,
            };
            let file_type = match entry.file_type() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if !file_type.is_file() {
                continue;
            }
            let file_name = match entry.file_name().into_string() {
                Ok(value) => value,
                Err(_) => continue,
            };
            let Some(stem) = file_name.strip_suffix(".json") else {
                continue;
            };
            let plugin_id = match PluginId::parse(stem) {
                Ok(value) => value,
                Err(_) => continue,
            };
            let record = self.read_record(&plugin_id);
            result.push(PermissionRecordView { plugin_id, record });
        }
        result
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

    /// 授予或撤回外部静态资源 CSP 放宽项；先原子写盘成功再返回最新记录。
    pub fn set_csp_static(
        &self,
        plugin_id: &PluginId,
        allowed: bool,
    ) -> anyhow::Result<AuthRecord> {
        self.mutate(plugin_id, |record| {
            record.csp.static_assets = allowed;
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

    /// 保存完整授权记录：逐项校验网络主机、工作区目录与配额，归一化后一次性原子写盘。
    pub fn save_record(
        &self,
        plugin_id: &PluginId,
        record: AuthRecord,
    ) -> anyhow::Result<AuthRecord> {
        let normalized = validate_record(record)?;
        let _guard = lock_recover(&self.mutation_lock);
        fs::create_dir_all(&self.auth_root).map_err(|error| {
            CogxError::internal(format!("failed to create auth directory: {error}"))
        })?;
        write_json_atomic(&self.record_path(plugin_id), &normalized)?;
        Ok(normalized)
    }

    /// 清除插件的授权记录：删除 `auth/<plugin_id>.json`，返回释放字节数；文件不存在返回 0。
    pub fn clear_record(&self, plugin_id: &PluginId) -> anyhow::Result<u64> {
        crate::residual::clear_auth(&self.workspace_root, plugin_id)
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
        let _guard = lock_recover(&self.mutation_lock);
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

// 校验待保存的完整授权记录：非法主机、目录或配额直接报错，重复项去重。
fn validate_record(record: AuthRecord) -> anyhow::Result<AuthRecord> {
    if record.quota_mb == 0 {
        return Err(CogxError::invalid_argument("quota_mb must be greater than 0").into());
    }
    let mut network: Vec<String> = Vec::new();
    for host in &record.network {
        let normalized = normalize_network_host(host)?;
        if !network.contains(&normalized) {
            network.push(normalized);
        }
    }
    let mut read: Vec<String> = Vec::new();
    for directory in &record.workspace.read {
        let normalized = normalize_grant_dir(directory)?;
        if !read.contains(&normalized) {
            read.push(normalized);
        }
    }
    let mut write: Vec<String> = Vec::new();
    for directory in &record.workspace.write {
        let normalized = normalize_grant_dir(directory)?;
        if !write.contains(&normalized) {
            write.push(normalized);
        }
    }
    Ok(AuthRecord {
        network,
        workspace: WorkspaceGrants { read, write },
        csp: record.csp,
        quota_mb: record.quota_mb,
    })
}

// 规整加载或设置时的授权记录：过滤非法主机/目录与重复项，非法配额回落默认值。
fn normalize_record(record: AuthRecord) -> AuthRecord {
    let mut network: Vec<String> = Vec::new();
    for host in record.network {
        match normalize_network_host(&host) {
            Ok(normalized) => {
                if !network.contains(&normalized) {
                    network.push(normalized);
                }
            }
            Err(_) => continue,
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
            Err(_) => continue,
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
            Err(_) => continue,
        }
    }
    let mut quota_mb = record.quota_mb;
    if quota_mb == 0 {
        quota_mb = AuthRecord::default().quota_mb;
    }
    AuthRecord {
        network,
        workspace: WorkspaceGrants { read, write },
        csp: record.csp,
        quota_mb,
    }
}

// 规整网络主机名：去空白转小写并拒绝空串、路径/查询/认证符号与空白。
fn normalize_network_host(raw: &str) -> anyhow::Result<String> {
    crate::validation::normalize_network_host(raw)
        .ok_or_else(|| CogxError::invalid_argument(format!("invalid network host: {raw}")).into())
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
