// storage API 分派：文本与二进制读写、列表、删除与用量。

use cogx_core::CogxError;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;

use super::DispatchOutput;
use crate::state::ServerState;

/// 只带相对路径的 storage 入参（list/delete 共用）。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoragePathParams {
    path: String,
}

/// `storage.read` 入参：路径与可选响应类型（`text` 默认 / `binary`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StorageReadParams {
    path: String,
    #[serde(default)]
    response_type: Option<String>,
}

/// `storage.write` 入参：路径、可选内容类型（`text` 默认 / `binary`）与文本内容。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StorageWriteParams {
    path: String,
    #[serde(default)]
    content_type: Option<String>,
    #[serde(default)]
    content: Option<String>,
}

// storage.read：默认按 UTF-8 返回文本；response_type=binary 时原始字节走二进制载荷。
pub(super) fn handle_storage_read(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let parsed: StorageReadParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid storage.read params: {error}"))
    })?;
    let response_type = parsed.response_type.as_deref().unwrap_or("text");
    if response_type != "text" && response_type != "binary" {
        return Err(CogxError::invalid_argument(format!(
            "unsupported storage.read response_type: {response_type}"
        ))
        .into());
    }
    let runtime = state.workspace_runtime(workspace_id)?;
    let bytes = runtime.storage.read(plugin_id, &parsed.path)?;
    if response_type == "binary" {
        return Ok(DispatchOutput {
            result: json!({ "byte_length": bytes.len() }),
            payload: Some(bytes),
        });
    }
    let content = String::from_utf8(bytes)
        .map_err(|_| CogxError::internal("stored file is not valid UTF-8"))?;
    Ok(DispatchOutput::json(json!({ "content": content })))
}

// storage.write：文本内容放在 params.content；二进制内容走原始载荷且 content_type=binary。
pub(super) fn handle_storage_write(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
    payload: &[u8],
) -> anyhow::Result<DispatchOutput> {
    let parsed: StorageWriteParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid storage.write params: {error}"))
    })?;
    let content_type = parsed.content_type.as_deref().unwrap_or("text");
    let runtime = state.workspace_runtime(workspace_id)?;
    match content_type {
        "binary" => {
            if parsed.content.is_some() {
                return Err(CogxError::invalid_argument(
                    "storage.write binary content must use binary payload",
                )
                .into());
            }
            runtime.storage.write(plugin_id, &parsed.path, payload)?;
        }
        "text" => {
            if !payload.is_empty() {
                return Err(CogxError::invalid_argument(
                    "storage.write text content must not carry binary payload",
                )
                .into());
            }
            let Some(content) = parsed.content else {
                return Err(CogxError::invalid_argument("storage.write requires content").into());
            };
            runtime
                .storage
                .write(plugin_id, &parsed.path, content.as_bytes())?;
        }
        other => {
            return Err(CogxError::invalid_argument(format!(
                "unsupported storage.write content_type: {other}"
            ))
            .into());
        }
    }
    Ok(DispatchOutput::json(json!({ "ok": true })))
}

pub(super) fn handle_storage_list(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let parsed: StoragePathParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid storage.list params: {error}"))
    })?;
    let runtime = state.workspace_runtime(workspace_id)?;
    let (entries, truncated) = runtime.storage.list(plugin_id, &parsed.path)?;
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

pub(super) fn handle_storage_delete(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let parsed: StoragePathParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid storage.delete params: {error}"))
    })?;
    let runtime = state.workspace_runtime(workspace_id)?;
    runtime.storage.delete(plugin_id, &parsed.path)?;
    Ok(DispatchOutput::json(json!({ "ok": true })))
}

pub(super) fn handle_storage_usage(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> anyhow::Result<DispatchOutput> {
    let runtime = state.workspace_runtime(workspace_id)?;
    let usage = runtime.storage.usage(plugin_id)?;
    Ok(DispatchOutput::json(json!({
        "used": usage.used,
        "quota": usage.quota,
    })))
}
