// storage API 分派：读写列表删除复用文件公共分派，这里只保留插件数据用量查询。

use cogx_core::contract::AuthRecord;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::quota_mb_to_bytes;
use serde_json::json;

use super::DispatchOutput;
use crate::state::ServerState;

/// `storage.usage`：返回已用字节数与按授权配额换算的字节数。
pub(super) async fn handle_storage_usage(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    auth: &AuthRecord,
) -> anyhow::Result<DispatchOutput> {
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let used = state
        .core
        .call(move |core| {
            let runtime = core.workspace_runtime(&workspace_id)?;
            runtime.storage().usage(&plugin_id)
        })
        .await??;
    Ok(DispatchOutput::json(json!({
        "used": used.used,
        "quota": quota_mb_to_bytes(auth.quota_mb),
    })))
}
