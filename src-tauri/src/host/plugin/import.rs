// 宿主导入 API：暂存准备、批量导入与剪贴板导入的薄适配层。
//
// 上传走 HTTP 写入全局缓存区；解压、扫描、批量导入与进度推送的领域逻辑在 Core 完成。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::clean_plugin_name;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::ImportCandidateView;
use cogx_core::contract::ImportOutcomeView;
use cogx_core::contract::ImportPathOutcomeView;
use cogx_core::contract::MAX_LOCAL_IMPORT_PATHS;
use cogx_core::contract::PluginImportClipboardParams;
use cogx_core::contract::PluginImportClipboardResult;
use cogx_core::contract::PluginImportCommitParams;
use cogx_core::contract::PluginImportCommitResult;
use cogx_core::contract::PluginImportFromPathsParams;
use cogx_core::contract::PluginImportFromPathsResult;
use cogx_core::contract::PluginImportPrepareParams;
use cogx_core::contract::PluginImportPrepareResult;
use cogx_core::import::ImportKind;
use cogx_core::import::ImportProgress;
use cogx_core::import::ImportSessionStatus;
use cogx_core::import::create_clipboard_session;
use cogx_core::import::create_path_session;
use cogx_core::import::load_session_meta;
use cogx_core::import::prepare_staging;
use cogx_core::import::validate_staging_id;
use cogx_core::time::now_unix_ms;
use serde_json::Value;
use serde_json::json;

use crate::host::parse_params;
use crate::host::result_value;
use crate::state::ServerState;

/// 准备暂存会话：zip 解压到 `content/` 并返回候选预览，进度通过宿主推送更新。
pub(crate) async fn handle_plugin_prepare_staging(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginImportPrepareParams = parse_params(params, "plugin.import.prepare")?;
    validate_staging_id(&parsed.staging_id)?;
    let staging_id = parsed.staging_id;
    let before = load_session_meta(&state.import_root, &staging_id)?;
    let import_root = state.import_root.clone();
    let blocking_state = Arc::clone(state);
    let blocking_id = staging_id.clone();
    let prepared = tokio::task::spawn_blocking(move || {
        let mut on_progress = |event: ImportProgress| {
            broadcast_import_progress(&blocking_state, &blocking_id, event);
        };
        prepare_staging(&import_root, &blocking_id, now_unix_ms(), &mut on_progress)
    })
    .await
    .map_err(|error| CogxError::internal(format!("prepare staging task failed: {error}")))?;
    match prepared {
        Ok(value) => {
            if before.kind == ImportKind::Zip {
                state.logger().log_system(
                    "info",
                    None,
                    None,
                    "import.extract",
                    "COMPLETED",
                    Some(format!("name={} staging={staging_id}", value.meta.source_name).as_str()),
                );
            } else if before.kind == ImportKind::Directory
                && before.status == ImportSessionStatus::Uploading
            {
                state.logger().log_system(
                    "info",
                    None,
                    None,
                    "import.upload",
                    "COMPLETED",
                    Some(
                        format!(
                            "kind=directory name={} staging={staging_id} bytes={} files={}",
                            value.meta.source_name, value.meta.size_bytes, value.meta.file_count
                        )
                        .as_str(),
                    ),
                );
            }
            let mut candidates: Vec<ImportCandidateView> = Vec::new();
            for candidate in &value.candidates {
                candidates.push(ImportCandidateView {
                    original_name: candidate.original_name.clone(),
                    plugin_name: clean_plugin_name(&candidate.original_name),
                });
            }
            result_value(PluginImportPrepareResult {
                staging_id,
                source_name: value.meta.source_name,
                candidates,
            })
        }
        Err(error) => {
            let event = if before.kind == ImportKind::Zip {
                "import.extract"
            } else {
                "import.upload"
            };
            state.logger().log_system(
                "error",
                None,
                None,
                event,
                "FAILED",
                Some(
                    format!(
                        "name={} staging={staging_id} error={error}",
                        before.source_name
                    )
                    .as_str(),
                ),
            );
            Err(error)
        }
    }
}

/// 批量导入暂存会话到指定工作区：串行执行，逐项返回成功/失败结果并推送进度。
pub(crate) async fn handle_plugin_import_staging(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginImportCommitParams = parse_params(params, "plugin.import.commit")?;
    let workspace_id = parsed.workspace_id;
    for staging_id in &parsed.staging_ids {
        validate_staging_id(staging_id)?;
    }
    if parsed.staging_ids.is_empty() {
        return result_value(PluginImportCommitResult {
            outcomes: Vec::new(),
        });
    }
    let staging_ids = parsed.staging_ids;
    let import_root = state.import_root.clone();
    let outcomes = state
        .core
        .call(move |core| core.run_import_batch(&workspace_id, &staging_ids, &import_root))
        .await??;
    result_value(PluginImportCommitResult { outcomes })
}

/// 剪贴板 HTML 导入：先落暂存会话，再复用批量导入管线。
pub(crate) async fn handle_plugin_import_clipboard(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginImportClipboardParams = parse_params(params, "plugin.import.clipboard")?;
    let workspace_id = parsed.workspace_id;
    let import_root = state.import_root.clone();
    let logger = state.logger();
    let name = parsed.name;
    let html = parsed.html;
    let session_root = import_root.clone();
    let staging_id = tokio::task::spawn_blocking(move || -> anyhow::Result<String> {
        let now = now_unix_ms();
        let (staging_id, meta) =
            create_clipboard_session(&session_root, name.as_deref(), &html, now)?;
        logger.log_system(
            "info",
            None,
            None,
            "import.upload",
            "COMPLETED",
            Some(
                format!(
                    "kind=html name={} staging={staging_id} bytes={}",
                    meta.source_name, meta.size_bytes
                )
                .as_str(),
            ),
        );
        Ok(staging_id)
    })
    .await
    .map_err(|error| CogxError::internal(format!("clipboard import task failed: {error}")))??;
    let batch_id = staging_id.clone();
    let mut outcomes = state
        .core
        .call(move |core| core.run_import_batch(&workspace_id, &[batch_id], &import_root))
        .await??;
    if outcomes.len() != 1 {
        return Err(CogxError::internal("clipboard import produced no outcome").into());
    }
    let Some(outcome): Option<ImportOutcomeView> = outcomes.pop() else {
        return Err(CogxError::internal("clipboard import produced no outcome").into());
    };
    result_value(PluginImportClipboardResult { outcome })
}

/// `plugin.import.from_paths`：从原生选择器返回的本地路径直接创建导入暂存会话。
///
/// 点击选择文件/文件夹走这里，Rust 直接读盘，不走 HTTP 上传；拖入场景仍走上传。
/// 多个路径逐个建会话并逐项返回结果，失败项不影响其他项；成功的 `staging_id` 交给现有
/// `plugin.import.prepare` 与 `commit`。
pub(crate) async fn handle_plugin_import_from_paths(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginImportFromPathsParams = parse_params(params, "plugin.import.from_paths")?;
    if parsed.paths.is_empty() {
        return Err(CogxError::invalid_argument("paths must not be empty").into());
    }
    if parsed.paths.len() > MAX_LOCAL_IMPORT_PATHS {
        return Err(CogxError::invalid_argument(format!(
            "too many paths: at most {MAX_LOCAL_IMPORT_PATHS} per request"
        ))
        .into());
    }
    let import_root = state.import_root.clone();
    let blocking_state = Arc::clone(state);
    let paths = parsed.paths;
    let outcomes =
        tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<ImportPathOutcomeView>> {
            let now = now_unix_ms();
            let mut outcomes: Vec<ImportPathOutcomeView> = Vec::new();
            for raw_path in paths {
                let path = std::path::PathBuf::from(&raw_path);
                let mut on_progress = |staging_id: &str, event: ImportProgress| {
                    broadcast_import_progress(&blocking_state, staging_id, event);
                };
                match create_path_session(&import_root, &path, now, &mut on_progress) {
                    Ok((staging_id, meta)) => {
                        blocking_state.logger().log_system(
                            "info",
                            None,
                            None,
                            "import.path",
                            "COMPLETED",
                            Some(
                                format!(
                                    "kind={} name={} staging={} bytes={} files={}",
                                    meta.kind.as_str(),
                                    meta.source_name,
                                    staging_id,
                                    meta.size_bytes,
                                    meta.file_count
                                )
                                .as_str(),
                            ),
                        );
                        outcomes.push(ImportPathOutcomeView {
                            path: raw_path,
                            ok: true,
                            staging_id: Some(staging_id),
                            error_code: None,
                            error_message: None,
                        });
                    }
                    Err(error) => {
                        let (code, message) = cogx_error_fields(&error);
                        let name = path
                            .file_name()
                            .and_then(|value| value.to_str())
                            .unwrap_or("?");
                        blocking_state.logger().log_system(
                            "warn",
                            None,
                            None,
                            "import.path",
                            "FAILED",
                            Some(
                                format!("name={name} code={} error={message}", code.as_str())
                                    .as_str(),
                            ),
                        );
                        outcomes.push(ImportPathOutcomeView {
                            path: raw_path,
                            ok: false,
                            staging_id: None,
                            error_code: Some(code),
                            error_message: Some(message),
                        });
                    }
                }
            }
            Ok(outcomes)
        })
        .await
        .map_err(|error| {
            CogxError::internal(format!("import from paths task failed: {error}"))
        })??;
    result_value(PluginImportFromPathsResult { outcomes })
}

// 把任意错误映射成稳定错误码与诊断说明，供逐路径结果使用。
fn cogx_error_fields(error: &anyhow::Error) -> (ErrorCode, String) {
    match error.downcast_ref::<CogxError>() {
        Some(cogx) => (cogx.code(), cogx.message.clone()),
        None => (ErrorCode::Internal, error.to_string()),
    }
}

// 向全部宿主连接推送一条导入进度事件；进度来自后台解压线程，通过 Core 队列投递。
fn broadcast_import_progress(state: &ServerState, staging_id: &str, event: ImportProgress) {
    let data = json!({
        "staging_id": staging_id,
        "phase": event.phase.as_str(),
        "current": event.current,
        "total": event.total,
    });
    if let Err(error) = state
        .core
        .call_blocking(move |core| core.broadcast_host_event("import-progress", data))
    {
        crate::state::log_core_call_failure(state, "import.progress", &error);
    }
}
