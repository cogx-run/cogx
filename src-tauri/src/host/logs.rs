// 宿主全局日志 API：按类型/级别/工作区/插件分页查询、导出当前筛选结果与按时间范围清理。

use std::sync::Arc;
use std::time::SystemTime;

use cogx_core::LOG_DIR_EXPORTS;
use cogx_core::LogCleanupFilter;
use cogx_core::LogFilter;
use cogx_core::contract::LogCleanupParams;
use cogx_core::contract::LogExportParams;
use cogx_core::contract::LogFilterOptionsResult;
use cogx_core::contract::LogListParams;
use cogx_core::contract::OkResult;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

// 构造查询/导出共用的筛选条件：归一化规则在 Core 的 LogFilter 里。
#[allow(clippy::too_many_arguments)]
fn build_filter(
    log_type: Option<&str>,
    levels: &[String],
    workspace_id: Option<&str>,
    plugin_id: Option<&str>,
    partition: Option<&str>,
    source: Option<&str>,
    plugin_search: Option<&str>,
    from_date: Option<&str>,
    to_date: Option<&str>,
) -> anyhow::Result<LogFilter> {
    LogFilter::from_parts(
        log_type,
        levels,
        workspace_id,
        plugin_id,
        partition,
        source,
        plugin_search,
        from_date,
        to_date,
    )
}

/// 分页查询日志：按时间倒序返回匹配记录，由 Rust 完成筛选与分页。
pub(super) async fn handle_log_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LogListParams = parse_params(params, "log.list")?;
    let filter = build_filter(
        parsed.log_type.as_deref(),
        &parsed.levels,
        parsed.workspace_id.as_deref(),
        parsed.plugin_id.as_deref(),
        parsed.partition.as_deref(),
        parsed.source.as_deref(),
        parsed.plugin_search.as_deref(),
        parsed.from_date.as_deref(),
        parsed.to_date.as_deref(),
    )?;
    let page = parsed.page.unwrap_or(1).max(1) as usize;
    let page_size = parsed.page_size.unwrap_or(30).clamp(1, 1000) as usize;
    let task_state = Arc::clone(state);
    let result = tokio::task::spawn_blocking(move || {
        task_state.logger().read_entries(&filter, page, page_size)
    })
    .await
    .map_err(|error| cogx_core::CogxError::internal(format!("log list task failed: {error}")))??;
    result_value(result)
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
        parsed.partition.as_deref(),
        parsed.source.as_deref(),
        parsed.plugin_search.as_deref(),
        parsed.from_date.as_deref(),
        parsed.to_date.as_deref(),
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
    result_value(result)
}

/// 读取日志筛选下拉选项（类型、级别、工作区、来源与分区）。
pub(super) async fn handle_log_filters(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let root = state.logger().root().to_path_buf();
    let options =
        tokio::task::spawn_blocking(move || cogx_core::logs::collect_filter_options(&root))
            .await
            .map_err(|error| {
                cogx_core::CogxError::internal(format!("log filters task failed: {error}"))
            })??;
    result_value(LogFilterOptionsResult {
        log_types: options.log_types,
        levels: options.levels,
        workspace_ids: options.workspace_ids,
        sources: options.sources,
        partitions: options.partitions,
    })
}

/// 在系统文件管理器中打开日志存储目录 `logs/`。
pub(super) async fn handle_log_open_dir(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let directory = state.logger().root().to_path_buf();
    cogx_fs::create_dir_all(&directory)?;
    crate::platform::opener::open_directory(state.app_handle.as_ref(), &directory)?;
    result_value(OkResult { ok: true })
}

/// 在系统文件管理器中打开日志导出目录。
pub(super) async fn handle_log_open_export_dir(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let directory = state.logger().root().join(LOG_DIR_EXPORTS);
    cogx_fs::create_dir_all(&directory)?;
    crate::platform::opener::open_directory(state.app_handle.as_ref(), &directory)?;
    result_value(OkResult { ok: true })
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
    result_value(result)
}
