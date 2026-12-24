// storage API 分派：文本与二进制读写、列表、删除与用量。

use cogx_core::CogxError;
use cogx_core::contract::AuthRecord;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::quota_mb_to_bytes;
use serde_json::Value;
use serde_json::json;

use super::DispatchOutput;
use super::file_params::WriteContent;
use super::file_params::parse_path_request;
use super::file_params::parse_read_request;
use super::file_params::parse_write_request;
use crate::state::ServerState;

/// `storage.read`：默认按 UTF-8 返回文本；`response_type=binary` 时原始字节走二进制载荷。
pub(super) async fn handle_storage_read(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let parsed = parse_read_request("storage.read", params)?;
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let path = parsed.path;
    let binary = parsed.binary;
    let bytes = state
        .core
        .call(move |core| {
            let runtime = core.workspace_runtime(&workspace_id)?;
            runtime.storage().read(&plugin_id, &path)
        })
        .await??;
    if binary {
        return Ok(DispatchOutput {
            result: json!({ "byte_length": bytes.len() }),
            payload: Some(bytes),
        });
    }
    let content = String::from_utf8(bytes)
        .map_err(|_| CogxError::internal("stored file is not valid UTF-8"))?;
    Ok(DispatchOutput::json(json!({ "content": content })))
}

/// `storage.write`：文本内容放在 `params.content`；二进制内容走原始载荷且 `content_type=binary`。
pub(super) async fn handle_storage_write(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
    payload: &[u8],
) -> anyhow::Result<DispatchOutput> {
    let parsed = parse_write_request("storage.write", params, payload)?;
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let payload_owned = payload.to_vec();
    state
        .core
        .call(move |core| -> anyhow::Result<()> {
            let runtime = core.workspace_runtime(&workspace_id)?;
            match parsed.content {
                WriteContent::Binary => {
                    runtime
                        .storage()
                        .write(&plugin_id, &parsed.path, &payload_owned)?;
                }
                WriteContent::Text(content) => {
                    runtime
                        .storage()
                        .write(&plugin_id, &parsed.path, content.as_bytes())?;
                }
            }
            Ok(())
        })
        .await??;
    Ok(DispatchOutput::json(json!({ "ok": true })))
}

/// `storage.list`：返回目录条目列表与是否因条目过多被截断。
pub(super) async fn handle_storage_list(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let path = parse_path_request("storage.list", params)?;
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let (entries, truncated) = state
        .core
        .call(move |core| {
            let runtime = core.workspace_runtime(&workspace_id)?;
            runtime.storage().list(&plugin_id, &path)
        })
        .await??;
    let mut output = Vec::new();
    for entry in entries {
        output.push(json!({
            "path": entry.path,
            "is_directory": entry.is_directory,
            "size": entry.size,
            "modified": entry.modified,
        }));
    }
    Ok(DispatchOutput::json(json!({
        "entries": output,
        "truncated": truncated,
    })))
}

/// `storage.delete`：删除指定文件或目录，路径越界由存储服务拒绝。
pub(super) async fn handle_storage_delete(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let path = parse_path_request("storage.delete", params)?;
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    state
        .core
        .call(move |core| -> anyhow::Result<()> {
            let runtime = core.workspace_runtime(&workspace_id)?;
            runtime.storage().delete(&plugin_id, &path)
        })
        .await??;
    Ok(DispatchOutput::json(json!({ "ok": true })))
}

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
