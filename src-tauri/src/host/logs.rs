// 宿主全局日志 API：按类型/级别/工作区/插件查询、导出当前筛选结果与按时间范围清理。

use std::sync::Arc;
use std::time::SystemTime;

use cogx_core::LogCleanupFilter;
use cogx_core::LogFilter;
use cogx_core::LogKind;
use cogx_core::cleanup_logs;
use cogx_core::export_entries;
use cogx_core::read_entries;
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

// 把可选日志类型文本解析成枚举；空串视为全部类型。
fn parse_log_kind(value: Option<&str>) -> anyhow::Result<Option<LogKind>> {
    let Some(text) = value else {
        return Ok(None);
    };
    if text.is_empty() || text == "all" {
        return Ok(None);
    }
    let kind = LogKind::parse(text)?;
    Ok(Some(kind))
}

// 把可选字符串字段规范化：空串视为不过滤。
fn normalize_filter_text(value: Option<&str>) -> Option<String> {
    let text = value?;
    if text.is_empty() {
        return None;
    }
    Some(text.to_string())
}

// 构造查询/导出共用的筛选条件。
fn build_filter(
    log_type: Option<&str>,
    levels: &[String],
    workspace_id: Option<&str>,
    plugin_id: Option<&str>,
) -> anyhow::Result<LogFilter> {
    let mut normalized_levels: Vec<String> = Vec::new();
    for level in levels {
        let trimmed = level.trim();
        if trimmed.is_empty() {
            continue;
        }
        normalized_levels.push(trimmed.to_ascii_lowercase());
    }
    Ok(LogFilter {
        log_type: parse_log_kind(log_type)?,
        levels: normalized_levels,
        workspace_id: normalize_filter_text(workspace_id),
        plugin_id: normalize_filter_text(plugin_id),
    })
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
    // 查询前刷出日志写线程队列，保证刚产生的记录立即可见。
    state.logger.flush();
    let root = state.logger.root().to_path_buf();
    let offset = parsed.offset.unwrap_or(0);
    let limit = parsed.limit.unwrap_or(200).min(1000);
    let result = tokio::task::spawn_blocking(move || read_entries(&root, &filter, offset, limit))
        .await
        .map_err(|error| {
            cogx_core::CogxError::internal(format!("log query task failed: {error}"))
        })??;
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
    state.logger.flush();
    let root = state.logger.root().to_path_buf();
    let result =
        tokio::task::spawn_blocking(move || export_entries(&root, &filter, SystemTime::now()))
            .await
            .map_err(|error| {
                cogx_core::CogxError::internal(format!("log export task failed: {error}"))
            })??;
    state.logger.log_system(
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
    let filter = LogCleanupFilter {
        log_type: parse_log_kind(parsed.log_type.as_deref())?,
        before_date: normalize_filter_text(parsed.before_date.as_deref()),
        from_date: normalize_filter_text(parsed.from_date.as_deref()),
        to_date: normalize_filter_text(parsed.to_date.as_deref()),
    };
    state.logger.flush();
    let root = state.logger.root().to_path_buf();
    let result = tokio::task::spawn_blocking(move || cleanup_logs(&root, &filter))
        .await
        .map_err(|error| {
            cogx_core::CogxError::internal(format!("log cleanup task failed: {error}"))
        })??;
    state.logger.log_system(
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
