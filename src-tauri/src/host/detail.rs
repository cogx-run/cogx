// 独立详情窗口 API：校验类型与目标后向窗口层发送详情窗口请求。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::DetailKind;
use cogx_core::contract::OkResult;
use cogx_core::contract::host_api::DetailOpenParams;
use cogx_core::runtime::WindowRequest;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// `detail.open`：打开插件详情、分屏预设编辑或说明书独立窗口。
pub(super) async fn handle_detail_open(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: DetailOpenParams = parse_params(params, "view.open_detail")?;
    let kind = parsed.kind;
    let target_id = parsed.target_id.trim().to_string();
    if kind != DetailKind::Preset && target_id.is_empty() {
        return Err(CogxError::invalid_argument("detail target_id is required").into());
    }
    let workspace_id = parsed.workspace_id.clone();
    let id_for_record = workspace_id.clone();
    let record = state
        .core
        .call(move |core| {
            let registry = core.workspace().registry();
            registry.record_or_not_found(&id_for_record)
        })
        .await??;
    let target_title = match parsed
        .title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => value.to_string(),
        None => {
            if target_id.is_empty() {
                kind.as_str().to_string()
            } else {
                target_id.clone()
            }
        }
    };
    let title = format!("{} · {}", record.name, target_title);
    let detail = format!("kind={} target={target_id}", kind.as_str());
    let ws = workspace_id.clone();
    state
        .core
        .call(move |core| {
            core.request_window(WindowRequest::OpenDetail {
                workspace_id: ws,
                kind,
                target_id,
                title,
            });
        })
        .await?;
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        None,
        "view.open_detail",
        "OPENED",
        Some(detail.as_str()),
    );
    result_value(OkResult { ok: true })
}
