//! 插件导入管线：上传会话记录、zip 安全解压、0–1 级扫描、命名清洗追号与搬入工作区。
//!
//! 上传与导入分离：上传只负责把字节落到全局缓存区并更新 `meta.json`；
//! `prepare_staging` 解压并校验内容；`import_staging` 敲定最终资源名并复制进工作区。
//! 当前支持插件与主题；缓存目录不主动清除，导入成功后仅在 `meta.json` 追加历史记录。

mod extract;
mod path;
mod place;
mod scan;
pub mod session;
mod types;

use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use self::place::rollback_import;
use self::place::stage_and_place_candidate;

use crate::contract::ImportResourceKind;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::error::CogxError;
use crate::plugin::clean::resolve_unique_plugin_name;
use crate::workspace::COGX_DIR_NAME;

pub(crate) use extract::extract_zip_safely;
pub use path::create_path_session;
pub use scan::CandidateSource;
pub use scan::ImportCandidate;
pub use scan::ScanResult;
pub use scan::scan_session_candidates;
pub use session::ImportHistoryEntry;
pub use session::ImportKind;
pub use session::ImportSessionStatus;
pub use session::ImportedPluginRecord;
pub use session::ImportedThemeRecord;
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
pub use session::with_session_meta_lock;
pub use types::ImportProgress;
pub use types::ImportProgressPhase;
pub use types::ImportRename;
pub use types::ImportedPlugin;
pub use types::ImportedResources;
pub use types::ImportedTheme;
pub use types::PreparedStaging;

/// 准备暂存会话：zip 解压到 `content/`（目录与 HTML 仅标记就绪），并扫描候选插件与主题。
///
/// 解压失败时把会话标记为 `failed` 并返回错误；解压与扫描都是阻塞 IO，由调用方放到阻塞线程执行。
pub fn prepare_staging(
    import_root: &Path,
    staging_id: &str,
    now_ms: i64,
    on_progress: &mut dyn FnMut(ImportProgress),
) -> anyhow::Result<PreparedStaging> {
    with_session_meta_lock(staging_id, || {
        prepare_staging_locked(import_root, staging_id, now_ms, on_progress)
    })
}

// 准备会话的实际流程；调用方已持有该会话的元数据锁。
fn prepare_staging_locked(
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

/// 把暂存会话导入工作区：逐个资源清洗追号、按类型复制进 `.cogx/plugins/` 或 `.cogx/themes/` 并追加导入历史。
///
/// `taken` 与 `taken_themes` 是当前工作区已占用的插件名与主题名集合（已有资源与同批先到者），
/// 调用方在批量导入间共享它们；成功导入的候选写入对应集合，失败时回滚本次写入的目录与占位。
/// 阻塞 IO，由调用方放到阻塞线程执行。
#[allow(clippy::too_many_arguments)]
pub fn import_staging(
    import_root: &Path,
    workspace_root: &Path,
    workspace_id: &WorkspaceId,
    staging_id: &str,
    taken: &mut BTreeSet<String>,
    taken_themes: &mut BTreeSet<String>,
    now_ms: i64,
    on_progress: &mut dyn FnMut(ImportProgress),
) -> anyhow::Result<ImportedResources> {
    import_staging_with_rename(
        import_root,
        workspace_root,
        workspace_id,
        staging_id,
        taken,
        taken_themes,
        now_ms,
        on_progress,
        None,
    )
}

/// 带二次命名覆写的暂存会话导入；仅单 HTML 插件会话支持覆写。
#[allow(clippy::too_many_arguments)]
pub fn import_staging_with_rename(
    import_root: &Path,
    workspace_root: &Path,
    workspace_id: &WorkspaceId,
    staging_id: &str,
    taken: &mut BTreeSet<String>,
    taken_themes: &mut BTreeSet<String>,
    now_ms: i64,
    on_progress: &mut dyn FnMut(ImportProgress),
    rename: Option<&ImportRename>,
) -> anyhow::Result<ImportedResources> {
    with_session_meta_lock(staging_id, || {
        import_staging_locked(
            import_root,
            workspace_root,
            workspace_id,
            staging_id,
            taken,
            taken_themes,
            now_ms,
            on_progress,
            rename,
        )
    })
}

// 导入会话的实际流程；调用方已持有该会话的元数据锁。
#[allow(clippy::too_many_arguments)]
fn import_staging_locked(
    import_root: &Path,
    workspace_root: &Path,
    workspace_id: &WorkspaceId,
    staging_id: &str,
    taken: &mut BTreeSet<String>,
    taken_themes: &mut BTreeSet<String>,
    now_ms: i64,
    on_progress: &mut dyn FnMut(ImportProgress),
    rename: Option<&ImportRename>,
) -> anyhow::Result<ImportedResources> {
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
    let rename = validate_import_rename(meta.kind, rename, scan_result.candidates.len())?;
    let cogx_root = workspace_root.join(COGX_DIR_NAME);
    let plugins_root = cogx_root.join("plugins");
    let themes_root = cogx_root.join("themes");
    let mut written_dirs: Vec<PathBuf> = Vec::new();
    let mut plugins: Vec<ImportedPlugin> = Vec::new();
    let mut themes: Vec<ImportedTheme> = Vec::new();
    let total = scan_result.candidates.len() as u64;
    let mut failure: Option<anyhow::Error> = None;
    for (index, candidate) in scan_result.candidates.iter().enumerate() {
        let original_name = candidate.original_name.clone();
        let raw_name = match candidate.kind {
            ImportResourceKind::Plugin => rename
                .as_ref()
                .and_then(|item| item.plugin_name.clone())
                .unwrap_or_else(|| original_name.clone()),
            ImportResourceKind::Theme => original_name.clone(),
        };
        let final_name = match candidate.kind {
            ImportResourceKind::Plugin => resolve_unique_plugin_name(&raw_name, taken),
            ImportResourceKind::Theme => resolve_unique_plugin_name(&raw_name, taken_themes),
        };
        let resource_name = match PluginName::parse(&final_name) {
            Ok(value) => value,
            Err(error) => {
                failure = Some(error);
                break;
            }
        };
        let target_root = match candidate.kind {
            ImportResourceKind::Plugin => &plugins_root,
            ImportResourceKind::Theme => &themes_root,
        };
        let title_override = match candidate.kind {
            ImportResourceKind::Plugin => rename.as_ref().and_then(|item| item.title.as_deref()),
            ImportResourceKind::Theme => None,
        };
        match stage_and_place_candidate(candidate, &resource_name, target_root, title_override) {
            Ok(target) => {
                match candidate.kind {
                    ImportResourceKind::Plugin => {
                        taken.insert(final_name);
                        plugins.push(ImportedPlugin {
                            original_name,
                            source: SourceId::local(),
                            plugin_name: resource_name,
                        });
                    }
                    ImportResourceKind::Theme => {
                        taken_themes.insert(final_name);
                        themes.push(ImportedTheme {
                            original_name,
                            source: SourceId::local(),
                            theme_name: resource_name,
                        });
                    }
                }
                written_dirs.push(target);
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
    if let Some(error) = failure {
        rollback_import(&written_dirs, &plugins, &themes, taken, taken_themes);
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
    for record in &plugins {
        history_plugins.push(ImportedPluginRecord {
            source: record.source.clone(),
            plugin_name: record.plugin_name.clone(),
        });
    }
    let mut history_themes: Vec<ImportedThemeRecord> = Vec::new();
    for theme in &themes {
        history_themes.push(ImportedThemeRecord {
            source: theme.source.clone(),
            theme_name: theme.theme_name.clone(),
        });
    }
    meta.imports.push(ImportHistoryEntry {
        workspace_id: workspace_id.clone(),
        imported_at: now_ms,
        plugins: history_plugins,
        themes: history_themes,
    });
    meta.status = ImportSessionStatus::Imported;
    meta.error = None;
    meta.updated_at = now_ms;
    if let Err(error) = save_session_meta(import_root, staging_id, &meta) {
        rollback_import(&written_dirs, &plugins, &themes, taken, taken_themes);
        return Err(error);
    }
    Ok(ImportedResources { plugins, themes })
}

// 校验单 HTML 的二次命名覆写：仅单候选 HTML 会话可用，覆写字段去空白后不得为空。
fn validate_import_rename(
    kind: ImportKind,
    rename: Option<&ImportRename>,
    candidate_count: usize,
) -> anyhow::Result<Option<ImportRename>> {
    let Some(value) = rename else {
        return Ok(None);
    };
    if kind != ImportKind::Html || candidate_count != 1 {
        return Err(CogxError::invalid_argument(
            "import rename override only applies to single html imports",
        )
        .into());
    }
    let plugin_name = match &value.plugin_name {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(CogxError::invalid_argument("plugin_name must not be empty").into());
            }
            Some(trimmed.to_string())
        }
        None => None,
    };
    let title = match &value.title {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(CogxError::invalid_argument("title must not be empty").into());
            }
            Some(trimmed.to_string())
        }
        None => None,
    };
    Ok(Some(ImportRename { plugin_name, title }))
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
