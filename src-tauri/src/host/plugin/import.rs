// 宿主导入 API：暂存准备、批量导入与剪贴板导入，含进度推送与结果组装。
//
// 上传走 HTTP 写入全局缓存区，本模块负责触发解压/扫描与复制进工作区，并写导入日志。

use std::collections::BTreeSet;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::clean_plugin_name;
use cogx_core::contract::ImportCandidateView;
use cogx_core::contract::ImportOutcomeView;
use cogx_core::contract::ImportedPluginView;
use cogx_core::contract::WorkspaceId;
use cogx_core::import::ImportKind;
use cogx_core::import::ImportProgress;
use cogx_core::import::ImportSessionStatus;
use cogx_core::import::UploadSessionMeta;
use cogx_core::import::create_clipboard_session;
use cogx_core::import::import_staging;
use cogx_core::import::load_session_meta;
use cogx_core::import::prepare_staging;
use cogx_core::import::validate_staging_id;
use cogx_core::time::now_unix_ms;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use crate::host::host_error_from;
use crate::host::parse_params;
use crate::state::ServerState;
use crate::workspace::WorkspaceRuntime;

/// `plugin.prepare_staging` 入参。
#[derive(Debug, Deserialize)]
struct StagingIdParams {
    /// 上传会话 ID。
    staging_id: String,
}

/// `plugin.import_staging` 入参：批量待导入会话列表。
#[derive(Debug, Deserialize)]
struct ImportStagingParams {
    /// 目标工作区短 ID。
    workspace_id: String,
    /// 待导入的上传会话 ID 列表，按顺序串行导入。
    staging_ids: Vec<String>,
}

/// `plugin.import_clipboard` 入参。
#[derive(Debug, Deserialize)]
struct ImportClipboardParams {
    /// 目标工作区短 ID。
    workspace_id: String,
    /// 可选插件名；为空时取 HTML 标题或兜底 `clipboard`。
    #[serde(default)]
    name: Option<String>,
    /// 粘贴的 HTML 源码。
    html: String,
}

/// 准备暂存会话：zip 解压到 `content/` 并返回候选预览，进度通过宿主推送更新。
pub(crate) async fn handle_plugin_prepare_staging(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: StagingIdParams = parse_params(params, "plugin.prepare_staging")?;
    validate_staging_id(&parsed.staging_id)?;
    let staging_id = parsed.staging_id;
    let before = load_session_meta(&state.import_root, &staging_id)?;
    let import_root = state.import_root.clone();
    let blocking_state = Arc::clone(state);
    let blocking_id = staging_id.clone();
    let prepared = tokio::task::spawn_blocking(move || {
        let progress_state = blocking_state;
        let progress_id = blocking_id.clone();
        let mut on_progress = move |event: ImportProgress| {
            broadcast_import_progress(&progress_state, &progress_id, event);
        };
        prepare_staging(&import_root, &blocking_id, now_unix_ms(), &mut on_progress)
    })
    .await
    .map_err(|error| CogxError::internal(format!("prepare staging task failed: {error}")))?;
    match prepared {
        Ok(value) => {
            if before.kind == ImportKind::Zip {
                state.logger.log_system(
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
                state.logger.log_system(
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
            Ok(json!({
                "staging_id": staging_id,
                "source_name": value.meta.source_name,
                "candidates": candidates,
            }))
        }
        Err(error) => {
            let event = if before.kind == ImportKind::Zip {
                "import.extract"
            } else {
                "import.upload"
            };
            state.logger.log_system(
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
    let parsed: ImportStagingParams = parse_params(params, "plugin.import_staging")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    for staging_id in &parsed.staging_ids {
        validate_staging_id(staging_id)?;
    }
    if parsed.staging_ids.is_empty() {
        return Ok(json!({ "outcomes": [] }));
    }
    let runtime = state.workspace_runtime(&workspace_id)?;
    let state_clone = Arc::clone(state);
    let runtime_clone = Arc::clone(&runtime);
    let workspace_clone = workspace_id;
    let staging_ids = parsed.staging_ids;
    let outcomes = tokio::task::spawn_blocking(move || {
        run_batch_import(&state_clone, &runtime_clone, &workspace_clone, &staging_ids)
    })
    .await
    .map_err(|error| CogxError::internal(format!("import staging task failed: {error}")))??;
    Ok(json!({ "outcomes": outcomes }))
}

/// 剪贴板 HTML 导入：先落暂存会话，再复用批量导入管线。
pub(crate) async fn handle_plugin_import_clipboard(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ImportClipboardParams = parse_params(params, "plugin.import_clipboard")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let state_clone = Arc::clone(state);
    let runtime_clone = Arc::clone(&runtime);
    let workspace_clone = workspace_id;
    let name = parsed.name;
    let html = parsed.html;
    let outcome = tokio::task::spawn_blocking(move || -> anyhow::Result<ImportOutcomeView> {
        let now = now_unix_ms();
        let (staging_id, meta) =
            create_clipboard_session(&state_clone.import_root, name.as_deref(), &html, now)?;
        state_clone.logger.log_system(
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
        let mut outcomes = run_batch_import(
            &state_clone,
            &runtime_clone,
            &workspace_clone,
            &[staging_id],
        )?;
        if outcomes.len() != 1 {
            return Err(CogxError::internal("clipboard import produced no outcome").into());
        }
        let Some(outcome) = outcomes.pop() else {
            return Err(CogxError::internal("clipboard import produced no outcome").into());
        };
        Ok(outcome)
    })
    .await
    .map_err(|error| CogxError::internal(format!("clipboard import task failed: {error}")))??;
    Ok(json!({ "outcome": outcome }))
}

// 在已持有的导入锁内批量串行导入，保证同批插件名追号连续且不互相抢名。
fn run_batch_import(
    state: &Arc<ServerState>,
    runtime: &Arc<WorkspaceRuntime>,
    workspace_id: &WorkspaceId,
    staging_ids: &[String],
) -> anyhow::Result<Vec<ImportOutcomeView>> {
    let _guard = match runtime.import_lock.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let _ = runtime.rescan();
    let mut taken = build_taken_names(runtime);
    let mut outcomes: Vec<ImportOutcomeView> = Vec::new();
    for staging_id in staging_ids {
        let before = match load_session_meta(&state.import_root, staging_id) {
            Ok(value) => value,
            Err(error) => {
                outcomes.push(failed_outcome_without_meta(
                    state,
                    workspace_id,
                    staging_id,
                    error,
                ));
                continue;
            }
        };
        let outcome = import_one_staging(
            state,
            runtime,
            workspace_id,
            staging_id,
            &before,
            &mut taken,
        );
        outcomes.push(outcome);
    }
    finish_workspace_import(state, runtime, workspace_id);
    Ok(outcomes)
}

// 收集工作区内已占用的插件名：扫描到的源码目录与收藏清单合并去重。
fn build_taken_names(runtime: &WorkspaceRuntime) -> BTreeSet<String> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for entry in runtime.entries_snapshot() {
        taken.insert(entry.plugin_name.as_str().to_string());
    }
    for (plugin_id, _) in runtime.scanned_snapshot() {
        if let Ok(name) = plugin_id.plugin_name() {
            taken.insert(name.as_str().to_string());
        }
    }
    taken
}

// 向全部宿主连接推送一条导入进度事件。
fn broadcast_import_progress(state: &ServerState, staging_id: &str, event: ImportProgress) {
    state.broadcast_host_event(
        "import-progress",
        json!({
            "staging_id": staging_id,
            "phase": event.phase.as_str(),
            "current": event.current,
            "total": event.total,
        }),
    );
}

// 导入单个会话；成功时登记收藏、推送日志并组装视图，失败时写 IMPORT_FAILED 日志。
fn import_one_staging(
    state: &Arc<ServerState>,
    runtime: &Arc<WorkspaceRuntime>,
    workspace_id: &WorkspaceId,
    staging_id: &str,
    before: &UploadSessionMeta,
    taken: &mut BTreeSet<String>,
) -> ImportOutcomeView {
    let progress_state = Arc::clone(state);
    let progress_id = staging_id.to_string();
    let mut on_progress = move |event: ImportProgress| {
        broadcast_import_progress(&progress_state, &progress_id, event);
    };
    let result = import_staging(
        &state.import_root,
        &runtime.root,
        workspace_id,
        staging_id,
        taken,
        now_unix_ms(),
        &mut on_progress,
    );
    match result {
        Ok(imported) => {
            register_favorites(state, runtime, workspace_id, &imported);
            let mut views: Vec<ImportedPluginView> = Vec::new();
            let mut names: Vec<String> = Vec::new();
            for plugin in &imported {
                names.push(format!(
                    "{}->{}",
                    plugin.original_name,
                    plugin.plugin_name.as_str()
                ));
                views.push(ImportedPluginView {
                    original_name: plugin.original_name.clone(),
                    plugin_id: plugin.plugin_id(),
                    source: plugin.source.clone(),
                    plugin_name: plugin.plugin_name.clone(),
                });
            }
            state.logger.log_system(
                "info",
                Some(workspace_id),
                None,
                "plugin.import",
                "IMPORTED",
                Some(
                    format!(
                        "staging={staging_id} name={} count={} names={}",
                        before.source_name,
                        imported.len(),
                        names.join(",")
                    )
                    .as_str(),
                ),
            );
            ImportOutcomeView {
                staging_id: staging_id.to_string(),
                source_name: before.source_name.clone(),
                ok: true,
                error_code: None,
                error_message: None,
                plugins: views,
            }
        }
        Err(error) => {
            let host_error = host_error_from(error);
            state.logger.log_system(
                "error",
                Some(workspace_id),
                None,
                "plugin.import",
                "IMPORT_FAILED",
                Some(
                    format!(
                        "staging={staging_id} name={} code={} error={}",
                        before.source_name,
                        host_error.code.as_str(),
                        host_error.message
                    )
                    .as_str(),
                ),
            );
            ImportOutcomeView {
                staging_id: staging_id.to_string(),
                source_name: before.source_name.clone(),
                ok: false,
                error_code: Some(host_error.code),
                error_message: Some(host_error.message),
                plugins: Vec::new(),
            }
        }
    }
}

// 会话记录读取失败时直接组装失败结果并记日志。
fn failed_outcome_without_meta(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
    staging_id: &str,
    error: anyhow::Error,
) -> ImportOutcomeView {
    let host_error = host_error_from(error);
    state.logger.log_system(
        "error",
        Some(workspace_id),
        None,
        "plugin.import",
        "IMPORT_FAILED",
        Some(
            format!(
                "staging={staging_id} code={} error={}",
                host_error.code.as_str(),
                host_error.message
            )
            .as_str(),
        ),
    );
    ImportOutcomeView {
        staging_id: staging_id.to_string(),
        source_name: String::new(),
        ok: false,
        error_code: Some(host_error.code),
        error_message: Some(host_error.message),
        plugins: Vec::new(),
    }
}

// 导入成功后的自动收藏：默认禁用，失败只记日志，不回滚已落盘的插件源码。
fn register_favorites(
    state: &Arc<ServerState>,
    runtime: &WorkspaceRuntime,
    workspace_id: &WorkspaceId,
    imported: &[cogx_core::import::ImportedPlugin],
) {
    let mut failure: Option<String> = None;
    {
        let mut store = match runtime.store.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for plugin in imported {
            if let Err(error) =
                store.add_favorite(plugin.source.clone(), plugin.plugin_name.clone())
            {
                failure = Some(error.to_string());
                break;
            }
        }
    }
    if let Some(message) = failure {
        state.logger.log_system(
            "error",
            Some(workspace_id),
            None,
            "plugin.import",
            "REGISTER_FAILED",
            Some(message.as_str()),
        );
    }
}

// 批量结束后刷新扫描缓存并通知宿主页面刷新插件列表。
fn finish_workspace_import(
    state: &Arc<ServerState>,
    runtime: &WorkspaceRuntime,
    workspace_id: &WorkspaceId,
) {
    if let Err(error) = runtime.rescan() {
        state.logger.log_system(
            "warn",
            Some(workspace_id),
            None,
            "plugin.import",
            "RESCAN_FAILED",
            Some(error.to_string().as_str()),
        );
    }
    state.notify_plugins_changed(workspace_id);
}
