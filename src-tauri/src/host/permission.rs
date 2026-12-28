// 宿主权限与配额 API：列出授权记录、读取单条、按目录与文件树浏览、打开授权弹窗与合并更新授权。
//
// 业务编排（落盘、快照同步、广播、审计）统一在 CoreRuntime 完成，这里只做参数解析与结果包装。

use std::sync::Arc;

use cogx_core::contract::AuthRecord;
use cogx_core::contract::OkResult;
use cogx_core::contract::PermissionDirsResult;
use cogx_core::contract::PermissionEntriesResult;
use cogx_core::contract::PermissionListDirsParams;
use cogx_core::contract::PermissionListParams;
use cogx_core::contract::PermissionListResult;
use cogx_core::contract::PermissionRecordResult;
use cogx_core::contract::PermissionUpdateParams;
use cogx_core::contract::PluginScopedParams;
use cogx_core::contract::SortOrder;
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
    records.sort_by(|left, right| left.plugin_id.cmp(&right.plugin_id));
    if parsed.order == Some(SortOrder::Desc) {
        records.reverse();
    }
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

/// 列出工作区内指定目录的直接子目录，供授权面板按目录勾选。
pub(super) async fn handle_permission_list_dirs(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionListDirsParams = parse_params(params, "permission.list_dirs")?;
    let dirs = state
        .core
        .call(move |core| {
            let runtime = core.workspace_data_runtime(&parsed.workspace_id)?;
            runtime.files().list_directories(&parsed.path)
        })
        .await??;
    result_value(PermissionDirsResult { dirs })
}

/// 列出授权文件树的直接子项（不含点开头项）。
pub(super) async fn handle_permission_list_entries(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionListDirsParams = parse_params(params, "permission.list_entries")?;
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

/// 合并更新授权：按补丁依次处理网络、目录与配额，返回最新授权记录。
pub(super) async fn handle_permission_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionUpdateParams = parse_params(params, "permission.set")?;
    let PermissionUpdateParams {
        workspace_id,
        plugin_id,
        network,
        workspace,
        csp,
        quota_mb,
    } = parsed;
    let record = state
        .core
        .call(move |core| {
            let mut record: Option<AuthRecord> = None;
            if let Some(network) = network {
                record = Some(core.set_permission_network(
                    &workspace_id,
                    &plugin_id,
                    &network.host,
                    network.allowed,
                )?);
            }
            if let Some(workspace) = workspace {
                record = Some(core.set_permission_workspace(
                    &workspace_id,
                    &plugin_id,
                    &workspace.access,
                    &workspace.path,
                    workspace.allowed,
                )?);
            }
            if let Some(csp) = csp
                && let Some(static_allowed) = csp.static_assets
            {
                record = Some(core.set_permission_csp_static(
                    &workspace_id,
                    &plugin_id,
                    static_allowed,
                )?);
            }
            if let Some(quota_mb) = quota_mb {
                let quota_mb = cogx_core::runtime::state::CoreRuntime::parse_quota_mb(quota_mb)?;
                record = Some(core.set_permission_quota(&workspace_id, &plugin_id, quota_mb)?);
            }
            match record {
                Some(value) => Ok(value),
                None => core.read_permission_record(&workspace_id, &plugin_id),
            }
        })
        .await??;
    result_value(PermissionRecordResult { record })
}
