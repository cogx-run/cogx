//! 源码导入管线：上传会话记录、zip 安全解压、0–1 级扫描、命名清洗追号与搬入工作区。
//!
//! 上传与导入分离：上传只负责把字节落到全局缓存区并更新 `meta.json`；
//! `prepare_staging` 解压并校验内容；`import_staging` 敲定最终插件名并复制进工作区。
//! 缓存目录不主动清除，导入成功后仅在 `meta.json` 追加历史记录。

mod extract;
mod place;
mod scan;
pub mod session;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use self::place::rollback_import;
use self::place::stage_and_place_plugin;

use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::error::CogxError;
use crate::file::write_atomic;
use crate::plugin::clean::resolve_unique_plugin_name;
use crate::plugin::meta::parse_index_meta;
use crate::workspace::COGX_DIR_NAME;

pub use scan::CandidateSource;
pub use scan::ImportCandidate;
pub use scan::ScanResult;
pub use scan::scan_session_candidates;
pub use session::ImportHistoryEntry;
pub use session::ImportKind;
pub use session::ImportSessionStatus;
pub use session::ImportedPluginRecord;
pub use session::StaleSessionOutcome;
pub use session::UploadSessionMeta;
pub use session::content_dir;
pub use session::create_session;
pub use session::generate_staging_id;
pub use session::load_session_meta;
pub use session::raw_file_path;
pub use session::save_session_meta;
pub use session::scan_stale_sessions;
pub use session::session_dir;
pub use session::validate_staging_id;

/// 导入进度阶段：解压按字节推进，导入按插件个数推进。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportProgressPhase {
    Extracting,
    Importing,
}

impl ImportProgressPhase {
    /// 推送帧里使用的稳定阶段文本。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Extracting => "extracting",
            Self::Importing => "importing",
        }
    }
}

/// 一次进度回调：当前完成量与总量。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportProgress {
    /// 当前所处阶段。
    pub phase: ImportProgressPhase,
    /// 已完成量：解压按字节计，导入按插件个数计。
    pub current: u64,
    /// 总量：解压按预估未压缩字节计，导入按候选插件个数计。
    pub total: u64,
}

/// 单个导入成功插件的映射：保留扫描出的原名与最终落盘名字。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedPlugin {
    /// 扫描出的原始名字（目录名、包名、文件名或标题）。
    pub original_name: String,
    /// 插件来源；导入固定为 `local`。
    pub source: SourceId,
    /// 最终落盘的插件名。
    pub plugin_name: PluginName,
}

impl ImportedPlugin {
    /// 拼出插件标识 `local.<plugin_name>`。
    pub fn plugin_id(&self) -> PluginId {
        PluginId::from_parts(&self.source, &self.plugin_name)
    }
}

/// 准备阶段结果：更新后的会话记录与扫描出的候选插件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedStaging {
    /// 用于预览的候选插件列表；空表示暂存内容里没有可用入口。
    pub candidates: Vec<ImportCandidate>,
    /// 更新后的会话记录。
    pub meta: UploadSessionMeta,
}

/// 准备暂存会话：zip 解压到 `content/`（目录与 HTML 仅标记就绪），并扫描候选插件。
///
/// 解压失败时把会话标记为 `failed` 并返回错误；解压与扫描都是阻塞 IO，由调用方放到阻塞线程执行。
pub fn prepare_staging(
    import_root: &Path,
    staging_id: &str,
    now_ms: i64,
    on_progress: &mut dyn FnMut(ImportProgress),
) -> anyhow::Result<PreparedStaging> {
    let mut meta = load_session_meta(import_root, staging_id)?;
    let content = content_dir(import_root, staging_id)?;
    match meta.kind {
        ImportKind::Zip => match meta.status {
            ImportSessionStatus::Extracted
            | ImportSessionStatus::Imported
            | ImportSessionStatus::ImportFailed => {}
            ImportSessionStatus::Uploaded | ImportSessionStatus::Failed => {
                meta.status = ImportSessionStatus::Extracting;
                meta.error = None;
                meta.updated_at = now_ms;
                save_session_meta(import_root, staging_id, &meta)?;
                let Some(raw_path) = raw_file_path(import_root, staging_id, ImportKind::Zip)?
                else {
                    return Err(CogxError::internal("missing zip staging file path").into());
                };
                let mut extract_callback = |current: u64, total: u64| {
                    on_progress(ImportProgress {
                        phase: ImportProgressPhase::Extracting,
                        current,
                        total,
                    });
                };
                let extract_result =
                    extract::extract_zip_safely(&raw_path, &content, &mut extract_callback);
                if let Err(error) = extract_result {
                    meta.status = ImportSessionStatus::Failed;
                    meta.error = Some(error.to_string());
                    meta.updated_at = now_ms;
                    let _ = save_session_meta(import_root, staging_id, &meta);
                    return Err(error);
                }
                meta.status = ImportSessionStatus::Extracted;
                meta.error = None;
                meta.updated_at = now_ms;
                save_session_meta(import_root, staging_id, &meta)?;
            }
            ImportSessionStatus::Uploading
            | ImportSessionStatus::Interrupted
            | ImportSessionStatus::Extracting => {
                return Err(CogxError::invalid_argument(
                    "import upload is not ready for extraction",
                )
                .into());
            }
        },
        ImportKind::Directory => match meta.status {
            ImportSessionStatus::Uploading | ImportSessionStatus::Uploaded => {
                // 目录逐文件上传完成后由 prepare 标记就绪
                meta.status = ImportSessionStatus::Extracted;
                meta.error = None;
                meta.updated_at = now_ms;
                save_session_meta(import_root, staging_id, &meta)?;
            }
            ImportSessionStatus::Extracted
            | ImportSessionStatus::Imported
            | ImportSessionStatus::ImportFailed => {}
            ImportSessionStatus::Interrupted
            | ImportSessionStatus::Failed
            | ImportSessionStatus::Extracting => {
                return Err(CogxError::invalid_argument("import upload is not ready").into());
            }
        },
        ImportKind::Html => match meta.status {
            ImportSessionStatus::Extracted
            | ImportSessionStatus::Imported
            | ImportSessionStatus::ImportFailed => {}
            ImportSessionStatus::Uploading
            | ImportSessionStatus::Uploaded
            | ImportSessionStatus::Interrupted
            | ImportSessionStatus::Failed
            | ImportSessionStatus::Extracting => {
                return Err(CogxError::invalid_argument("import upload is not ready").into());
            }
        },
    }
    let html_raw = if meta.kind == ImportKind::Html {
        raw_file_path(import_root, staging_id, ImportKind::Html)?
    } else {
        None
    };
    let scan_result =
        scan_session_candidates(meta.kind, &meta.source_name, &content, html_raw.as_deref())?;
    Ok(PreparedStaging {
        candidates: scan_result.candidates,
        meta,
    })
}

/// 把暂存会话导入工作区：逐个插件清洗追号、复制进 `.cogx/plugins/` 并追加导入历史。
///
/// `taken` 是当前工作区已占用的插件名集合（已有插件与同批先到者），调用方在批量导入间共享它；
/// 成功导入的候选会写入 `taken`，失败时回滚本次写入的目录与占位。阻塞 IO，由调用方放到阻塞线程执行。
pub fn import_staging(
    import_root: &Path,
    workspace_root: &Path,
    workspace_id: &WorkspaceId,
    staging_id: &str,
    taken: &mut BTreeSet<String>,
    now_ms: i64,
    on_progress: &mut dyn FnMut(ImportProgress),
) -> anyhow::Result<Vec<ImportedPlugin>> {
    let mut meta = load_session_meta(import_root, staging_id)?;
    match meta.status {
        ImportSessionStatus::Extracted
        | ImportSessionStatus::Imported
        | ImportSessionStatus::ImportFailed => {}
        _ => {
            return Err(CogxError::invalid_argument("import staging is not prepared").into());
        }
    }
    let content = content_dir(import_root, staging_id)?;
    let html_raw = if meta.kind == ImportKind::Html {
        raw_file_path(import_root, staging_id, ImportKind::Html)?
    } else {
        None
    };
    let scan_result =
        scan_session_candidates(meta.kind, &meta.source_name, &content, html_raw.as_deref())?;
    if scan_result.candidates.is_empty() {
        let message = scan_result.empty_reason().to_string();
        mark_import_failed(import_root, staging_id, &mut meta, &message, now_ms);
        return Err(CogxError::invalid_argument(message).into());
    }
    let cogx_root = workspace_root.join(COGX_DIR_NAME);
    let plugins_root = cogx_root.join("plugins");
    let temp_root = cogx_root.join("cache").join("import").join(staging_id);
    let mut written_dirs: Vec<PathBuf> = Vec::new();
    let mut records: Vec<ImportedPlugin> = Vec::new();
    let total = scan_result.candidates.len() as u64;
    let mut failure: Option<anyhow::Error> = None;
    for (index, candidate) in scan_result.candidates.iter().enumerate() {
        let final_name = resolve_unique_plugin_name(&candidate.original_name, taken);
        let plugin_name = match PluginName::parse(&final_name) {
            Ok(value) => value,
            Err(error) => {
                failure = Some(error);
                break;
            }
        };
        match stage_and_place_plugin(candidate, &plugin_name, &temp_root, &plugins_root) {
            Ok(target) => {
                taken.insert(final_name);
                written_dirs.push(target);
                records.push(ImportedPlugin {
                    original_name: candidate.original_name.clone(),
                    source: SourceId::local(),
                    plugin_name,
                });
                on_progress(ImportProgress {
                    phase: ImportProgressPhase::Importing,
                    current: (index as u64) + 1,
                    total,
                });
            }
            Err(error) => {
                failure = Some(error);
                break;
            }
        }
    }
    let _ = fs::remove_dir_all(&temp_root);
    if let Some(error) = failure {
        rollback_import(&written_dirs, &records, taken);
        mark_import_failed(
            import_root,
            staging_id,
            &mut meta,
            &error.to_string(),
            now_ms,
        );
        return Err(error);
    }
    let mut history_plugins: Vec<ImportedPluginRecord> = Vec::new();
    for record in &records {
        history_plugins.push(ImportedPluginRecord {
            source: record.source.clone(),
            plugin_name: record.plugin_name.clone(),
        });
    }
    meta.imports.push(ImportHistoryEntry {
        workspace_id: workspace_id.clone(),
        imported_at: now_ms,
        plugins: history_plugins,
    });
    meta.status = ImportSessionStatus::Imported;
    meta.error = None;
    meta.updated_at = now_ms;
    if let Err(error) = save_session_meta(import_root, staging_id, &meta) {
        rollback_import(&written_dirs, &records, taken);
        return Err(error);
    }
    Ok(records)
}

/// 校验并规整上传源文件名或目录名：非空、不超过 200 字符、不含路径分隔符与控制字符。
///
/// 返回去掉首尾空白后的名字；规则放在 core，HTTP 层只负责把错误转成响应。
pub fn validate_source_name(raw: &str) -> anyhow::Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CogxError::invalid_argument("source name must not be empty").into());
    }
    if trimmed.chars().count() > 200 {
        return Err(CogxError::invalid_argument("source name is too long").into());
    }
    for ch in trimmed.chars() {
        let code = ch as u32;
        if code < 0x20 || code == 0x7f {
            return Err(
                CogxError::invalid_argument("source name contains a control character").into(),
            );
        }
        if ch == '/' || ch == '\\' {
            return Err(CogxError::invalid_argument(
                "source name must not contain a path separator",
            )
            .into());
        }
    }
    Ok(trimmed.to_string())
}

/// 把剪贴板 HTML 写成暂存会话（HTML 形态、直接就绪），返回 staging_id 与会话记录。
///
/// 名字优先用调用方传入值；未给时从 HTML 的 `#cogx-meta` 或 `<title>` 取标题，再兜底 `clipboard`。
pub fn create_clipboard_session(
    import_root: &Path,
    name: Option<&str>,
    html: &str,
    now_ms: i64,
) -> anyhow::Result<(String, UploadSessionMeta)> {
    let provided = match name {
        Some(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        None => None,
    };
    let source_name = match provided {
        Some(value) => value,
        None => title_from_html(html).unwrap_or_else(|| "clipboard".to_string()),
    };
    let (staging_id, mut meta) = create_session(
        import_root,
        ImportKind::Html,
        &source_name,
        Some(html.len() as u64),
        now_ms,
    )?;
    let Some(raw_path) = raw_file_path(import_root, &staging_id, ImportKind::Html)? else {
        return Err(CogxError::internal("missing html staging file path").into());
    };
    write_atomic(&raw_path, html.as_bytes())?;
    meta.status = ImportSessionStatus::Extracted;
    meta.size_bytes = html.len() as u64;
    meta.file_count = 1;
    meta.updated_at = now_ms;
    save_session_meta(import_root, &staging_id, &meta)?;
    Ok((staging_id, meta))
}

// 从 HTML 的元数据或 <title> 取展示标题；没有标题时返回 None。
fn title_from_html(html: &str) -> Option<String> {
    let placeholder = PluginName::parse("placeholder").ok()?;
    let meta = parse_index_meta(&placeholder, html.as_bytes());
    let trimmed = meta.title.trim();
    if trimmed.is_empty() || trimmed == placeholder.as_str() {
        return None;
    }
    Some(trimmed.to_string())
}

// 把失败原因写回会话记录；写盘失败不覆盖原始错误。
fn mark_import_failed(
    import_root: &Path,
    staging_id: &str,
    meta: &mut UploadSessionMeta,
    message: &str,
    now_ms: i64,
) {
    meta.status = ImportSessionStatus::ImportFailed;
    meta.error = Some(message.to_string());
    meta.updated_at = now_ms;
    let _ = save_session_meta(import_root, staging_id, meta);
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
