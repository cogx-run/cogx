// 宿主缓存管理 API：列出导入会话与缓存占用，按会话清理或清空缓存。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::cache_report_filtered;
use cogx_core::clean_import_sessions;
use cogx_core::clear_cache;
use cogx_core::contract::CacheCleanParams;
use cogx_core::contract::CacheCleanResult;
use cogx_core::contract::CacheListParams;
use cogx_core::contract::resolve_page;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 分页列出导入会话与缓存总占用；排序、分页与统计均由 Core 完成。
pub(super) async fn handle_cache_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: CacheListParams = parse_params(params, "cache.list")?;
    let window = resolve_page(parsed.page, parsed.page_size);
    let cache_root = state.cache_root.clone();
    let import_root = state.import_root.clone();
    let status = parsed.status;
    let search = parsed.search;
    let report = tokio::task::spawn_blocking(move || {
        cache_report_filtered(
            &cache_root,
            &import_root,
            window.page,
            window.page_size,
            status.as_deref(),
            search.as_deref(),
        )
    })
    .await
    .map_err(|error| CogxError::internal(format!("cache list task failed: {error}")))??;
    result_value(report)
}

/// 清理指定导入会话，或清空整个缓存目录；两种方式互斥。
pub(super) async fn handle_cache_clean(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: CacheCleanParams = parse_params(params, "cache.clean")?;
    if !parsed.clear_all && parsed.staging_ids.is_empty() {
        return Err(
            CogxError::invalid_argument("cache.clean requires staging_ids or clear_all").into(),
        );
    }
    let cache_root = state.cache_root.clone();
    let import_root = state.import_root.clone();
    let clear_all = parsed.clear_all;
    let staging_ids = parsed.staging_ids;
    let outcome = tokio::task::spawn_blocking(move || {
        if clear_all {
            clear_cache(&cache_root)
        } else {
            clean_import_sessions(&import_root, &staging_ids)
        }
    })
    .await
    .map_err(|error| CogxError::internal(format!("cache clean task failed: {error}")))??;
    state.logger().log_system(
        "info",
        None,
        None,
        "cache.clean",
        "CLEANED",
        Some(
            format!(
                "clear_all={} removed={} freed_bytes={}",
                clear_all, outcome.removed_sessions, outcome.freed_bytes
            )
            .as_str(),
        ),
    );
    result_value(CacheCleanResult {
        removed_sessions: outcome.removed_sessions,
        freed_bytes: outcome.freed_bytes,
    })
}
