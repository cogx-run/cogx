// 宿主全局日志 API：按类型/级别/工作区/插件查询、导出当前筛选结果与按时间范围清理。

use std::sync::Arc;
use std::time::SystemTime;

use cogx_core::LogCleanupFilter;
use cogx_core::LogFilter;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// 日志查询入参。
#[derive(Debug, Deserialize)]
struct LogQueryParams {
    #[serde(default)]
    log_type: Option<String>,
    #[serde(default)]
    levels: Vec<String>,
    #[serde(default)]
    workspace_id: Option<String>,
    #[serde(default)]
    plugin_id: Option<String>,
    #[serde(default)]
    offset: Option<usize>,
    #[serde(default)]
    limit: Option<usize>,
}

/// 日志导出入参：筛选字段与查询一致。
#[derive(Debug, Deserialize)]
struct LogExportParams {
    #[serde(default)]
    log_type: Option<String>,
    #[serde(default)]
    levels: Vec<String>,
    #[serde(default)]
    workspace_id: Option<String>,
    #[serde(default)]
    plugin_id: Option<String>,
}

/// 日志清理入参：按类型与日期范围删除。
#[derive(Debug, Deserialize)]
struct LogCleanupParams {
    #[serde(default)]
    log_type: Option<String>,
    #[serde(default)]
    before_date: Option<String>,
    #[serde(default)]
    from_date: Option<String>,
    #[serde(default)]
    to_date: Option<String>,
}

// 构造查询/导出共用的筛选条件：归一化规则在 Core 的 LogFilter 里。
fn build_filter(
    log_type: Option<&str>,
    levels: &[String],
    workspace_id: Option<&str>,
    plugin_id: Option<&str>,
) -> anyhow::Result<LogFilter> {
    LogFilter::from_parts(log_type, levels, workspace_id, plugin_id)
}

/// 查询日志：按时间倒序返回匹配记录，支持 offset/limit 分页。
pub(super) async fn handle_log_query(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LogQueryParams = parse_params(params, "log.query")?;
    let filter = build_filter(
        parsed.log_type.as_deref(),
        &parsed.levels,
        parsed.workspace_id.as_deref(),
        parsed.plugin_id.as_deref(),
    )?;
    let offset = parsed.offset.unwrap_or(0);
    let limit = parsed.limit.unwrap_or(200).min(1000);
    let task_state = Arc::clone(state);
    let result = tokio::task::spawn_blocking(move || {
        task_state.logger().read_entries(&filter, offset, limit)
    })
    .await
    .map_err(|error| cogx_core::CogxError::internal(format!("log query task failed: {error}")))??;
    Ok(serde_json::to_value(&result)?)
}

/// 导出当前筛选结果到 `<logs>/exports/` 下的 JSONL 文件。
pub(super) async fn handle_log_export(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LogExportParams = parse_params(params, "log.export")?;
    let filter = build_filter(
        parsed.log_type.as_deref(),
        &parsed.levels,
        parsed.workspace_id.as_deref(),
        parsed.plugin_id.as_deref(),
    )?;
    let task_state = Arc::clone(state);
    let result = tokio::task::spawn_blocking(move || {
        task_state
            .logger()
            .export_entries(&filter, SystemTime::now())
    })
    .await
    .map_err(|error| {
        cogx_core::CogxError::internal(format!("log export task failed: {error}"))
    })??;
    state.logger().log_system(
        "info",
        None,
        None,
        "log.export",
        "COMPLETED",
        Some(
            format!(
                "file={} count={} bytes={}",
                result.path, result.count, result.bytes
            )
            .as_str(),
        ),
    );
    Ok(serde_json::to_value(&result)?)
}

/// 按时间范围与日志类型清理日志文件。
pub(super) async fn handle_log_cleanup(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LogCleanupParams = parse_params(params, "log.cleanup")?;
    let filter = LogCleanupFilter::from_parts(
        parsed.log_type.as_deref(),
        parsed.before_date.as_deref(),
        parsed.from_date.as_deref(),
        parsed.to_date.as_deref(),
    )?;
    let task_state = Arc::clone(state);
    let result = tokio::task::spawn_blocking(move || task_state.logger().cleanup_logs(&filter))
        .await
        .map_err(|error| {
            cogx_core::CogxError::internal(format!("log cleanup task failed: {error}"))
        })??;
    state.logger().log_system(
        "info",
        None,
        None,
        "log.cleanup",
        "COMPLETED",
        Some(
            format!(
                "deleted_files={} freed_bytes={}",
                result.deleted_files, result.freed_bytes
            )
            .as_str(),
        ),
    );
    Ok(json!(result))
}
