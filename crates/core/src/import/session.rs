//! 导入上传会话的落盘记录：`meta.json` 读写、状态机与启动扫描。
//!
//! 目录结构：`<import_root>/<staging_id>/` 下放 `meta.json`、原始 zip/html 文件与 `content/` 展开目录。
//! 缓存目录不主动清除；启动扫描只把中断的会话状态标记为 `interrupted` 并交给上层记日志。

use cogx_fs as fs;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;

use serde::Deserialize;
use serde::Serialize;

use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::error::CogxError;
use crate::file::write_json_atomic;
use crate::lock_recover;

/// 会话记录文件名。
pub const SESSION_META_FILE: &str = "meta.json";
/// zip 原始包文件名。
pub const ZIP_RAW_FILE: &str = "package.zip";
/// 单 HTML 原始文件名。
pub const HTML_RAW_FILE: &str = "source.html";
/// 解压后的普通文件夹名。
pub const CONTENT_DIR_NAME: &str = "content";
/// staging_id 长度：16 字节随机数转 32 位小写十六进制。
const STAGING_ID_LEN: usize = 32;
const STAGING_ID_BYTES: usize = 16;
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
/// 生成 staging_id 遇到冲突时的最大重试次数。
const CREATE_SESSION_ATTEMPTS: usize = 8;

/// 上传内容类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportKind {
    Zip,
    Html,
    Directory,
}

impl ImportKind {
    /// 日志与消息里使用的稳定文本。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::Html => "html",
            Self::Directory => "directory",
        }
    }
}

/// 上传会话状态机。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportSessionStatus {
    /// 正在接收上传字节。
    Uploading,
    /// 上传完成，等待解压（仅 zip）。
    Uploaded,
    /// 解压进行中。
    Extracting,
    /// 内容就绪，可导入工作区。
    Extracted,
    /// 上传或解压被进程退出打断；启动扫描发现后标记。
    Interrupted,
    /// 解压或准备失败。
    Failed,
    /// 至少成功导入过一次；缓存文件保留，可二次导入。
    Imported,
    /// 最近一次导入失败；历史成功记录仍在 `imports` 中。
    ImportFailed,
}

impl ImportSessionStatus {
    /// 日志与消息里使用的稳定文本。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Uploading => "uploading",
            Self::Uploaded => "uploaded",
            Self::Extracting => "extracting",
            Self::Extracted => "extracted",
            Self::Interrupted => "interrupted",
            Self::Failed => "failed",
            Self::Imported => "imported",
            Self::ImportFailed => "import_failed",
        }
    }

    // 是否处于进行中的中间态；启动扫描把它们视为被中断。
    fn is_transient(&self) -> bool {
        matches!(self, Self::Uploading | Self::Extracting)
    }
}

/// 一次成功导入的单个插件记录：来源固定为 `local`，名字为最终落盘名。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedPluginRecord {
    /// 插件来源；导入固定 `local`。
    pub source: SourceId,
    /// 导入后的最终插件名。
    pub plugin_name: PluginName,
}

/// 一次成功导入的单个主题记录：来源固定为 `local`，名字为最终落盘名。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedThemeRecord {
    /// 主题来源；导入固定 `local`。
    pub source: SourceId,
    /// 导入后的最终主题名。
    pub theme_name: PluginName,
}

/// 一次成功导入的历史记录，供缓存管理展示与二次导入追溯。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportHistoryEntry {
    /// 导入到的目标工作区。
    pub workspace_id: WorkspaceId,
    /// 导入完成时间（Unix 毫秒）。
    pub imported_at: i64,
    /// 本次导入落盘的插件列表。
    pub plugins: Vec<ImportedPluginRecord>,
    /// 本次导入落盘的主题列表；旧记录缺失时按空数组处理。
    #[serde(default)]
    pub themes: Vec<ImportedThemeRecord>,
}

/// 上传会话落盘记录：目录名即 staging_id，文件内部不重复存。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadSessionMeta {
    /// 上传内容类型。
    pub kind: ImportKind,
    /// 源文件名、目录名或标题。
    pub source_name: String,
    /// 当前状态。
    pub status: ImportSessionStatus,
    /// 失败或中断原因；正常为空。
    #[serde(default)]
    pub error: Option<String>,
    /// 请求头声明的总字节数；未知为空。
    #[serde(default)]
    pub declared_size_bytes: Option<u64>,
    /// 实际接收并落盘的字节数。
    #[serde(default)]
    pub size_bytes: u64,
    /// 实际接收的文件数（zip / html 为 1）。
    #[serde(default)]
    pub file_count: u64,
    /// 会话创建时间（Unix 毫秒）。
    pub created_at: i64,
    /// 最近一次状态更新时间（Unix 毫秒）。
    pub updated_at: i64,
    /// 成功导入的历史；二次导入继续追加，不覆盖。
    #[serde(default)]
    pub imports: Vec<ImportHistoryEntry>,
}

/// 启动扫描发现的中断或损坏会话。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaleSessionOutcome {
    /// 进行中的会话被标记为 `interrupted`。
    Interrupted {
        staging_id: String,
        kind: ImportKind,
        source_name: String,
        size_bytes: u64,
    },
    /// `meta.json` 缺失或无法解析，未改动文件。
    Corrupted { staging_id: String },
}

/// 生成 32 位小写十六进制的 staging_id，与目录名一一对应。
pub fn generate_staging_id() -> anyhow::Result<String> {
    let mut bytes = [0u8; STAGING_ID_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| {
        CogxError::internal(format!("failed to read system random source: {error}"))
    })?;
    let mut output = String::with_capacity(STAGING_ID_LEN);
    for byte in bytes {
        output.push(HEX_DIGITS[(byte >> 4) as usize] as char);
        output.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
    }
    Ok(output)
}

/// 校验 staging_id 必须为 32 位小写十六进制，挡住目录穿越。
pub fn validate_staging_id(value: &str) -> anyhow::Result<()> {
    if !crate::validation::is_lower_hex_32(value) {
        return Err(
            CogxError::invalid_argument("staging id must be 32 lowercase hex characters").into(),
        );
    }
    Ok(())
}

/// 会话目录：`<import_root>/<staging_id>`。
pub fn session_dir(import_root: &Path, staging_id: &str) -> anyhow::Result<PathBuf> {
    validate_staging_id(staging_id)?;
    Ok(import_root.join(staging_id))
}

/// 会话记录文件路径：`<会话目录>/meta.json`。
pub fn meta_file_path(import_root: &Path, staging_id: &str) -> anyhow::Result<PathBuf> {
    Ok(session_dir(import_root, staging_id)?.join(SESSION_META_FILE))
}

/// 展开内容目录：`<会话目录>/content`。
pub fn content_dir(import_root: &Path, staging_id: &str) -> anyhow::Result<PathBuf> {
    Ok(session_dir(import_root, staging_id)?.join(CONTENT_DIR_NAME))
}

/// 原始上传文件路径：zip 为 `package.zip`，单 HTML 为 `source.html`，目录上传没有原始包。
pub fn raw_file_path(
    import_root: &Path,
    staging_id: &str,
    kind: ImportKind,
) -> anyhow::Result<Option<PathBuf>> {
    let dir = session_dir(import_root, staging_id)?;
    match kind {
        ImportKind::Zip => Ok(Some(dir.join(ZIP_RAW_FILE))),
        ImportKind::Html => Ok(Some(dir.join(HTML_RAW_FILE))),
        ImportKind::Directory => Ok(None),
    }
}

/// 在同一暂存会话的互斥锁内执行闭包：串行化上传、准备与导入对 `meta.json` 的读改写。
///
/// 锁按 `staging_id` 分桶，不同会话互不阻塞；闭包内直接调用读写函数，不再重复加锁。
pub fn with_session_meta_lock<T>(staging_id: &str, action: impl FnOnce() -> T) -> T {
    fn lock_for(staging_id: &str) -> Arc<Mutex<()>> {
        static LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
        let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
        let mut guard = lock_recover(map);
        Arc::clone(
            guard
                .entry(staging_id.to_string())
                .or_insert_with(|| Arc::new(Mutex::new(()))),
        )
    }
    let lock = lock_for(staging_id);
    let _guard = lock_recover(&lock);
    action()
}

/// 从磁盘读取会话记录；缺失返回 `NOT_FOUND`，内容损坏返回 `INVALID_ARGUMENT`。
pub fn load_session_meta(
    import_root: &Path,
    staging_id: &str,
) -> anyhow::Result<UploadSessionMeta> {
    let path = meta_file_path(import_root, staging_id)?;
    let raw = match fs::read_to_string(&path) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(
                CogxError::not_found(format!("import session not found: {staging_id}")).into(),
            );
        }
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to read import session meta: {error}"
            ))
            .into());
        }
    };
    serde_json::from_str(&raw).map_err(|error| {
        CogxError::invalid_argument(format!("invalid import session meta: {error}")).into()
    })
}

/// 原子写回会话记录：先落盘成功再由调用方使用新状态。
pub fn save_session_meta(
    import_root: &Path,
    staging_id: &str,
    meta: &UploadSessionMeta,
) -> anyhow::Result<()> {
    let path = meta_file_path(import_root, staging_id)?;
    write_json_atomic(&path, meta)
}

/// 创建新会话目录并写入初始 `meta.json`（状态为 `uploading`）。
///
/// 返回 staging_id 与初始记录；目录创建使用原子 `create_dir`，冲突时重新生成随机 id。
pub fn create_session(
    import_root: &Path,
    kind: ImportKind,
    source_name: &str,
    declared_size_bytes: Option<u64>,
    now_ms: i64,
) -> anyhow::Result<(String, UploadSessionMeta)> {
    fs::create_dir_all(import_root).map_err(|error| {
        CogxError::internal(format!("failed to create import cache directory: {error}"))
    })?;
    let mut created_dir: Option<PathBuf> = None;
    let mut staging_id = String::new();
    for _ in 0..CREATE_SESSION_ATTEMPTS {
        let candidate = generate_staging_id()?;
        let directory = import_root.join(&candidate);
        match fs::create_dir(&directory) {
            Ok(()) => {
                staging_id = candidate;
                created_dir = Some(directory);
                break;
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to create import session directory: {error}"
                ))
                .into());
            }
        }
    }
    let Some(directory) = created_dir else {
        return Err(CogxError::internal("failed to allocate unique staging id").into());
    };
    if kind == ImportKind::Directory {
        fs::create_dir_all(directory.join(CONTENT_DIR_NAME)).map_err(|error| {
            CogxError::internal(format!(
                "failed to create import content directory: {error}"
            ))
        })?;
    }
    let meta = UploadSessionMeta {
        kind,
        source_name: source_name.to_string(),
        status: ImportSessionStatus::Uploading,
        error: None,
        declared_size_bytes,
        size_bytes: 0,
        file_count: 0,
        created_at: now_ms,
        updated_at: now_ms,
        imports: Vec::new(),
    };
    if let Err(error) = save_session_meta(import_root, &staging_id, &meta) {
        let _ = fs::remove_dir_all(&directory);
        return Err(error);
    }
    Ok((staging_id, meta))
}

/// 启动时扫描缓存区的全部会话：把进行中的会话标记为 `interrupted`，不删除任何缓存文件。
///
/// 返回本次发现的中断与损坏记录，由宿主持久化日志；其余已完成会话保持原状态。
pub fn scan_stale_sessions(
    import_root: &Path,
    now_ms: i64,
) -> anyhow::Result<Vec<StaleSessionOutcome>> {
    let entries = match fs::read_dir(import_root) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to scan import cache directory: {error}"
            ))
            .into());
        }
    };
    let mut directory_names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            CogxError::internal(format!("failed to read import cache entry: {error}"))
        })?;
        let file_type = entry.file_type().map_err(|error| {
            CogxError::internal(format!("failed to inspect import cache entry: {error}"))
        })?;
        if !file_type.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(|value| value.to_string()) else {
            continue;
        };
        directory_names.push(name);
    }
    directory_names.sort();
    let mut outcomes: Vec<StaleSessionOutcome> = Vec::new();
    for directory_name in directory_names {
        if validate_staging_id(&directory_name).is_err() {
            continue;
        }
        let mut meta = match load_session_meta(import_root, &directory_name) {
            Ok(value) => value,
            Err(_) => {
                outcomes.push(StaleSessionOutcome::Corrupted {
                    staging_id: directory_name,
                });
                continue;
            }
        };
        if !meta.status.is_transient() {
            continue;
        }
        let previous_kind = meta.kind;
        let source_name = meta.source_name.clone();
        let size_bytes = meta.size_bytes;
        meta.status = ImportSessionStatus::Interrupted;
        meta.error = Some("interrupted by application exit".to_string());
        meta.updated_at = now_ms;
        save_session_meta(import_root, &directory_name, &meta)?;
        outcomes.push(StaleSessionOutcome::Interrupted {
            staging_id: directory_name,
            kind: previous_kind,
            source_name,
            size_bytes,
        });
    }
    Ok(outcomes)
}
