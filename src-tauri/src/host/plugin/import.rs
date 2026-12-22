// 宿主导入 API：暂存准备、批量导入与剪贴板导入的薄适配层。
//
// 上传走 HTTP 写入全局缓存区；解压、扫描、批量导入与进度推送的领域逻辑在 Core 完成。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::clean_plugin_name;
use cogx_core::contract::ImportCandidateView;
use cogx_core::contract::ImportOutcomeView;
use cogx_core::contract::WorkspaceId;
use cogx_core::import::ImportKind;
use cogx_core::import::ImportProgress;
use cogx_core::import::ImportSessionStatus;
use cogx_core::import::create_clipboard_session;
use cogx_core::import::load_session_meta;
use cogx_core::import::prepare_staging;
use cogx_core::import::validate_staging_id;
use cogx_core::time::now_unix_ms;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use crate::host::parse_params;
use crate::state::ServerState;

/// `plugin.import.prepare` 入参。
#[derive(Debug, Deserialize)]
struct StagingIdParams {
    /// 上传会话 ID。
    staging_id: String,
}

/// `plugin.import.commit` 入参：批量待导入会话列表。
#[derive(Debug, Deserialize)]
struct ImportStagingParams {
    /// 目标工作区短 ID。
    workspace_id: WorkspaceId,
    /// 待导入的上传会话 ID 列表，按顺序串行导入。
    staging_ids: Vec<String>,
}

/// `plugin.import.clipboard` 入参。
#[derive(Debug, Deserialize)]
struct ImportClipboardParams {
    /// 目标工作区短 ID。
    workspace_id: WorkspaceId,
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
    let parsed: StagingIdParams = parse_params(params, "plugin.import.prepare")?;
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
    let parsed: ImportStagingParams = parse_params(params, "plugin.import.commit")?;
    let workspace_id = parsed.workspace_id;
    for staging_id in &parsed.staging_ids {
        validate_staging_id(staging_id)?;
    }
    if parsed.staging_ids.is_empty() {
        return Ok(json!({ "outcomes": [] }));
    }
    let runtime = state.workspace_runtime(&workspace_id)?;
    let state_clone = Arc::clone(state);
    let staging_ids = parsed.staging_ids;
    let outcomes = tokio::task::spawn_blocking(move || {
        state_clone.core.run_import_batch(
            &runtime,
            &workspace_id,
            &staging_ids,
            &state_clone.import_root,
        )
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
    let parsed: ImportClipboardParams = parse_params(params, "plugin.import.clipboard")?;
    let workspace_id = parsed.workspace_id;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let state_clone = Arc::clone(state);
    let name = parsed.name;
    let html = parsed.html;
    let outcome = tokio::task::spawn_blocking(move || -> anyhow::Result<ImportOutcomeView> {
        let now = now_unix_ms();
        let (staging_id, meta) =
            create_clipboard_session(&state_clone.import_root, name.as_deref(), &html, now)?;
        state_clone.logger().log_system(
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
        let mut outcomes = state_clone.core.run_import_batch(
            &runtime,
            &workspace_id,
            &[staging_id],
            &state_clone.import_root,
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
