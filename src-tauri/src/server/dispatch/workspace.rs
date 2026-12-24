// workspace API 分派：用户文件的读写、列表与回收站软删除，全部按授权表判定。

use cogx_core::CogxError;
use cogx_core::contract::AuthRecord;
use cogx_core::contract::WorkspaceId;
use cogx_core::time::now_unix_ms;
use serde_json::Value;
use serde_json::json;

use super::DispatchOutput;
use super::file_params::WriteContent;
use super::file_params::parse_path_request;
use super::file_params::parse_read_request;
use super::file_params::parse_write_request;
use crate::state::ServerState;

/// `workspace.read`：未授权返回 `PERMISSION_DENIED`；`binary` 时原始字节走二进制载荷。
pub(super) async fn handle_workspace_read(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    auth: &AuthRecord,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let parsed = parse_read_request("workspace.read", params)?;
    let workspace_id = workspace_id.clone();
    let auth = auth.clone();
    let path = parsed.path;
    let binary = parsed.binary;
    let bytes = state
        .core
        .call(move |core| {
            let runtime = core.workspace_runtime(&workspace_id)?;
            runtime.files().read(runtime.permissions(), &auth, &path)
        })
        .await??;
    if binary {
        return Ok(DispatchOutput {
            result: json!({ "byte_length": bytes.len() }),
            payload: Some(bytes),
        });
    }
    let content = String::from_utf8(bytes)
        .map_err(|_| CogxError::internal("workspace file is not valid UTF-8"))?;
    Ok(DispatchOutput::json(json!({ "content": content })))
}

/// `workspace.write`：文本放 `params.content`，二进制走原始载荷，父目录自动创建。
pub(super) async fn handle_workspace_write(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    auth: &AuthRecord,
    params: Value,
    payload: &[u8],
) -> anyhow::Result<DispatchOutput> {
    let parsed = parse_write_request("workspace.write", params, payload)?;
    let workspace_id = workspace_id.clone();
    let auth = auth.clone();
    let payload_owned = payload.to_vec();
    state
        .core
        .call(move |core| -> anyhow::Result<()> {
            let runtime = core.workspace_runtime(&workspace_id)?;
            match parsed.content {
                WriteContent::Binary => {
                    runtime.files().write(
                        runtime.permissions(),
                        &auth,
                        &parsed.path,
                        &payload_owned,
                    )?;
                }
                WriteContent::Text(content) => {
                    runtime.files().write(
                        runtime.permissions(),
                        &auth,
                        &parsed.path,
                        content.as_bytes(),
                    )?;
                }
            }
            Ok(())
        })
        .await??;
    Ok(DispatchOutput::json(json!({ "ok": true })))
}

/// `workspace.list`：根目录只列出已授权 read 范围的条目。
pub(super) async fn handle_workspace_list(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    auth: &AuthRecord,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let path = parse_path_request("workspace.list", params)?;
    let workspace_id = workspace_id.clone();
    let auth = auth.clone();
    let (entries, truncated) = state
        .core
        .call(move |core| {
            let runtime = core.workspace_runtime(&workspace_id)?;
            runtime.files().list(runtime.permissions(), &auth, &path)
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

/// `workspace.delete`：移入工作区回收站（软删），未授权拒绝，删不存在的已授权路径视为成功。
pub(super) async fn handle_workspace_delete(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    auth: &AuthRecord,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let path = parse_path_request("workspace.delete", params)?;
    let workspace_id = workspace_id.clone();
    let auth = auth.clone();
    state
        .core
        .call(move |core| -> anyhow::Result<()> {
            let runtime = core.workspace_runtime(&workspace_id)?;
            runtime.files().delete(
                runtime.permissions(),
                &auth,
                &path,
                runtime.trash(),
                now_unix_ms(),
            )
        })
        .await??;
    Ok(DispatchOutput::json(json!({ "ok": true })))
}
