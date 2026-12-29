// 宿主权限与配额 API：列出授权记录、读取单条、浏览文件树、打开授权弹窗与保存完整授权记录。
//
// 业务编排（落盘、快照同步、广播、审计）统一在 CoreRuntime 完成，这里只做参数解析与结果包装。

use std::sync::Arc;

use cogx_core::contract::OkResult;
use cogx_core::contract::PermissionEntriesResult;
use cogx_core::contract::PermissionListParams;
use cogx_core::contract::PermissionListResult;
use cogx_core::contract::PermissionPathParams;
use cogx_core::contract::PermissionRecordResult;
use cogx_core::contract::PermissionRecordView;
use cogx_core::contract::PermissionSaveParams;
use cogx_core::contract::PluginScopedParams;
use cogx_core::contract::SortOrder;
use cogx_core::contract::SortRule;
use cogx_core::contract::apply_sort;
use cogx_core::contract::contains_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use cogx_core::runtime::WindowRequest;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出工作区全部已落盘授权记录。
pub(super) async fn handle_permission_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionListParams = parse_params(params, "permission.list")?;
    let workspace_id = parsed.workspace_id;
    let mut records = state
        .core
        .call(move |core| core.list_permission_records(&workspace_id))
        .await??;
    if let Some(needle) = normalize_search(parsed.search.as_deref()) {
        records.retain(|item| contains_search(item.plugin_id.as_str(), &needle));
    }
    let rules: [SortRule<PermissionRecordView>; 1] = [SortRule {
        keys: &["default", "id"],
        default_order: SortOrder::Asc,
        compare: Some(|left, right| left.plugin_id.cmp(&right.plugin_id)),
    }];
    apply_sort(
        &mut records,
        parsed.sort.as_deref(),
        parsed.order,
        &rules,
        "permission",
    )?;
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_records, total, has_more) = paginate(records, window);
    result_value(PermissionListResult {
        records: page_records,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    })
}

/// 读取插件的当前授权记录；未登记时返回默认记录。
pub(super) async fn handle_permission_detail(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "permission.detail")?;
    let record = state
        .core
        .call(move |core| core.read_permission_record(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    result_value(PermissionRecordResult { record })
}

/// 列出授权文件树的直接子项（不含点开头项）。
pub(super) async fn handle_permission_list_entries(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionPathParams = parse_params(params, "permission.list_entries")?;
    let entries = state
        .core
        .call(move |core| {
            let runtime = core.workspace_data_runtime(&parsed.workspace_id)?;
            runtime.files().list_grant_entries(&parsed.path)
        })
        .await??;
    result_value(PermissionEntriesResult { entries })
}

/// 打开指定插件的独立授权弹窗。
pub(super) async fn handle_permission_open_dialog(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "permission.open_dialog")?;
    let workspace_id = parsed.workspace_id;
    let plugin_id = parsed.plugin_id;
    state
        .core
        .call(move |core| -> anyhow::Result<()> {
            core.request_window(WindowRequest::OpenAuthPrompt {
                workspace_id,
                plugin_id,
            });
            Ok(())
        })
        .await??;
    result_value(OkResult { ok: true })
}

/// 保存完整授权记录：一次性校验落盘并返回归一化后的最新记录。
pub(super) async fn handle_permission_save(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionSaveParams = parse_params(params, "permission.save")?;
    let workspace_id = parsed.workspace_id;
    let plugin_id = parsed.plugin_id;
    let record = parsed.record;
    let record = state
        .core
        .call(move |core| core.save_permission_record(&workspace_id, &plugin_id, record))
        .await??;
    result_value(PermissionRecordResult { record })
}
