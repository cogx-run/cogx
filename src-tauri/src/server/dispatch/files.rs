// 文件 API 公共分派：storage 与 workspace 共用文本/二进制读写、列表与删除协议。

use cogx_core::contract::AuthRecord;
use cogx_core::contract::PluginId;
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

/// 文件 API 命名空间：storage 走插件数据目录，workspace 走用户工作区并受授权表约束。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileNamespace {
    Storage,
    Workspace,
}

impl FileNamespace {
    // 二进制响应缺少载荷之外的 UTF-8 错误文案，沿用两个命名空间各自的诊断文本。
    fn invalid_utf8_message(self) -> &'static str {
        match self {
            Self::Storage => "stored file is not valid UTF-8",
            Self::Workspace => "workspace file is not valid UTF-8",
        }
    }
}

/// 文件 API 公共读实现：文本按 UTF-8 返回，二进制走响应载荷。
pub(super) async fn handle_file_read(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    auth: &AuthRecord,
    namespace: FileNamespace,
    method: &str,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let parsed = parse_read_request(method, params)?;
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let auth = auth.clone();
    let path = parsed.path;
    let bytes = state
        .core
        .call(move |core| {
            let runtime = core.workspace_runtime(&workspace_id)?;
            match namespace {
                FileNamespace::Storage => runtime.storage().read(&plugin_id, &path),
                FileNamespace::Workspace => {
                    runtime.files().read(runtime.permissions(), &auth, &path)
                }
            }
        })
        .await??;
    if parsed.binary {
        return Ok(DispatchOutput {
            result: json!({ "byte_length": bytes.len() }),
            payload: Some(bytes),
        });
    }
    // 内容不是合法 UTF-8 属于调用方请求方式不对（要了文本），不是宿主故障：归 INVALID_ARGUMENT，
    // 让插件按错误码改用二进制读取，同时保留可读提示。
    let content = String::from_utf8(bytes)
        .map_err(|_| cogx_core::CogxError::invalid_argument(namespace.invalid_utf8_message()))?;
    Ok(DispatchOutput::json(json!({ "content": content })))
}

/// 文件 API 公共写实现：文本放 `params.content`，二进制走原始载荷。
#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_file_write(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    auth: &AuthRecord,
    namespace: FileNamespace,
    method: &str,
    params: Value,
    payload: &[u8],
) -> anyhow::Result<DispatchOutput> {
    let parsed = parse_write_request(method, params, payload)?;
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let auth = auth.clone();
    let payload_owned = payload.to_vec();
    state
        .core
        .call(move |core| -> anyhow::Result<()> {
            let runtime = core.workspace_runtime(&workspace_id)?;
            let write = |bytes: &[u8]| -> anyhow::Result<()> {
                match namespace {
                    FileNamespace::Storage => {
                        runtime.storage().write(&plugin_id, &parsed.path, bytes)?;
                    }
                    FileNamespace::Workspace => {
                        runtime
                            .files()
                            .write(runtime.permissions(), &auth, &parsed.path, bytes)?;
                    }
                }
                Ok(())
            };
            match parsed.content {
                WriteContent::Binary => write(payload_owned.as_slice())?,
                WriteContent::Text(content) => write(content.as_bytes())?,
            }
            if namespace == FileNamespace::Storage
                && let Ok(usage) = runtime.storage().usage(&plugin_id)
            {
                core.maybe_warn_storage_quota(&workspace_id, &plugin_id, usage.used, usage.quota);
            }
            Ok(())
        })
        .await??;
    Ok(DispatchOutput::json(json!({ "ok": true })))
}

/// 文件 API 公共列表实现：返回目录条目列表与是否截断。
pub(super) async fn handle_file_list(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    auth: &AuthRecord,
    namespace: FileNamespace,
    method: &str,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let path = parse_path_request(method, params)?;
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let auth = auth.clone();
    let (entries, truncated) = state
        .core
        .call(move |core| {
            let runtime = core.workspace_runtime(&workspace_id)?;
            match namespace {
                FileNamespace::Storage => runtime.storage().list(&plugin_id, &path),
                FileNamespace::Workspace => {
                    runtime.files().list(runtime.permissions(), &auth, &path)
                }
            }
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

/// 文件 API 公共删除实现：storage 硬删，workspace 移入回收站。
pub(super) async fn handle_file_delete(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    auth: &AuthRecord,
    namespace: FileNamespace,
    method: &str,
    params: Value,
) -> anyhow::Result<DispatchOutput> {
    let path = parse_path_request(method, params)?;
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let auth = auth.clone();
    state
        .core
        .call(move |core| -> anyhow::Result<()> {
            let runtime = core.workspace_runtime(&workspace_id)?;
            match namespace {
                FileNamespace::Storage => runtime.storage().delete(&plugin_id, &path),
                FileNamespace::Workspace => {
                    let auth = auth.clone();
                    runtime.files().delete(
                        runtime.permissions(),
                        &auth,
                        &path,
                        runtime.trash(),
                        now_unix_ms(),
                    )
                }
            }
        })
        .await??;
    Ok(DispatchOutput::json(json!({ "ok": true })))
}
