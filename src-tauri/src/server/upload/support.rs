use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use axum::http::header::CACHE_CONTROL;
use axum::http::header::CONTENT_TYPE;
use axum::response::Response;
use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::HostError;
use cogx_core::import::ImportKind;
use cogx_core::import::ImportSessionStatus;
use cogx_core::import::UploadSessionMeta;
use cogx_core::import::create_session;
use cogx_core::import::load_session_meta;
use cogx_core::import::save_session_meta;
use cogx_core::time::now_unix_ms;
use futures_util::StreamExt;
use serde_json::Value;
use tokio::io::AsyncWriteExt;

use super::super::auth::HostRoute;
use crate::state::ServerState;

// 通过文件层创建上传目标文件，再交给 tokio 异步写入；文件句柄创建走阻塞线程。
pub(super) async fn open_upload_file(path: &std::path::Path) -> std::io::Result<tokio::fs::File> {
    let owned = path.to_path_buf();
    let file = tokio::task::spawn_blocking(move || cogx_fs::create_file(&owned))
        .await
        .map_err(std::io::Error::other)??;
    Ok(tokio::fs::File::from_std(file))
}

// 通过文件层递归创建上传目录。
pub(super) async fn create_upload_dir(path: &std::path::Path) -> std::io::Result<()> {
    let owned = path.to_path_buf();
    tokio::task::spawn_blocking(move || cogx_fs::create_dir_all(&owned))
        .await
        .map_err(std::io::Error::other)?
}

/// 流式写盘失败信息：已接收字节数与中断说明。
pub(super) struct UploadStreamFailure {
    /// 失败前已写入的字节数。
    pub(super) received: u64,
    /// 中断或写盘失败说明。
    pub(super) message: String,
}

// 把请求体流式写入目标文件并刷新；返回接收字节数，失败时带回已接收字节与说明。
pub(super) async fn stream_request_to_file(
    request: Request,
    mut file: tokio::fs::File,
) -> Result<u64, UploadStreamFailure> {
    let mut received: u64 = 0;
    let mut stream_failure: Option<String> = None;
    let mut stream = request.into_body().into_data_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = match chunk {
            Ok(value) => value,
            Err(error) => {
                stream_failure = Some(format!("upload stream interrupted: {error}"));
                break;
            }
        };
        if let Err(error) = file.write_all(&bytes).await {
            stream_failure = Some(format!("failed to write upload file: {error}"));
            break;
        }
        received = received.saturating_add(bytes.len() as u64);
    }
    if let Err(error) = file.flush().await
        && stream_failure.is_none()
    {
        stream_failure = Some(format!("failed to flush upload file: {error}"));
    }
    drop(file);
    match stream_failure {
        Some(message) => Err(UploadStreamFailure { received, message }),
        None => Ok(received),
    }
}

// 上传端点只接受宿主域请求；插件域直接 404。
pub(super) fn require_host_route(route: &HostRoute) -> Result<(), Response> {
    match route {
        HostRoute::Host => Ok(()),
        HostRoute::Plugin { .. } => Err(error_response(ErrorCode::NotFound, "not found")),
    }
}

// 统一 ui-api 鉴权：请求已落在宿主域，令牌必须是有效宿主窗口令牌。
pub(super) async fn require_host_auth(
    state: &ServerState,
    headers: &HeaderMap,
) -> Result<(), Response> {
    let header = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok());
    let token_text = match header {
        Some(value) => value
            .strip_prefix("Bearer ")
            .or_else(|| value.strip_prefix("bearer "))
            .unwrap_or("")
            .trim(),
        None => "",
    };
    let identity = if token_text.is_empty() {
        None
    } else {
        let token_text = token_text.to_string();
        match state
            .core
            .call(move |core| core.authenticate(&token_text))
            .await
        {
            Ok(value) => value,
            Err(error) => {
                let message = error.to_string();
                state.logger().log_system(
                    "error",
                    None,
                    None,
                    "import.upload",
                    "INTERNAL",
                    Some(message.as_str()),
                );
                return Err(error_response(
                    ErrorCode::Internal,
                    "host authentication failed",
                ));
            }
        }
    };
    let allowed = match identity {
        Some(value) => value.is_host_window(),
        None => false,
    };
    if allowed {
        return Ok(());
    }
    log_upload(
        state,
        "warn",
        "DENIED",
        "missing or invalid host window token".to_string(),
    );
    Err(error_response(
        ErrorCode::PermissionDenied,
        "missing or invalid host window token",
    ))
}

// 在阻塞线程上创建上传会话，避免在异步处理器里同步做目录与文件 IO。
pub(super) async fn create_session_blocking(
    state: &ServerState,
    kind: ImportKind,
    source_name: &str,
    declared_size: Option<u64>,
) -> anyhow::Result<(String, UploadSessionMeta)> {
    let import_root = state.import_root.clone();
    let source_name = source_name.to_string();
    let now = now_unix_ms();
    tokio::task::spawn_blocking(move || {
        create_session(&import_root, kind, &source_name, declared_size, now)
    })
    .await
    .map_err(|error| CogxError::internal(format!("upload session task failed: {error}")))?
}

// 在阻塞线程上读取上传会话记录。
pub(super) async fn load_session_meta_blocking(
    state: &ServerState,
    staging_id: &str,
) -> anyhow::Result<UploadSessionMeta> {
    let import_root = state.import_root.clone();
    let staging_id = staging_id.to_string();
    tokio::task::spawn_blocking(move || load_session_meta(&import_root, &staging_id))
        .await
        .map_err(|error| CogxError::internal(format!("upload meta task failed: {error}")))?
}

// 在锁内读改写会话记录并原子落盘，避免并发上传互相覆盖；文件 IO 走阻塞线程。
pub(super) async fn mutate_session_meta<F>(
    state: &Arc<ServerState>,
    staging_id: &str,
    mutate: F,
) -> anyhow::Result<UploadSessionMeta>
where
    F: FnOnce(&mut UploadSessionMeta) + Send + 'static,
{
    let state = Arc::clone(state);
    let staging_id = staging_id.to_string();
    tokio::task::spawn_blocking(move || {
        cogx_core::import::with_session_meta_lock(
            &staging_id,
            || -> anyhow::Result<UploadSessionMeta> {
                let mut meta = load_session_meta(&state.import_root, &staging_id)?;
                mutate(&mut meta);
                save_session_meta(&state.import_root, &staging_id, &meta)?;
                Ok(meta)
            },
        )
    })
    .await
    .map_err(|error| CogxError::internal(format!("upload meta task failed: {error}")))?
}

// 上传中断或写入失败时把进行中的会话标记为 interrupted；保留缓存文件不删除。
pub(super) async fn mark_session_interrupted(
    state: &Arc<ServerState>,
    staging_id: &str,
    message: &str,
) {
    let message = message.to_string();
    if let Err(error) = mutate_session_meta(state, staging_id, move |meta| {
        if meta.status == ImportSessionStatus::Uploading
            || meta.status == ImportSessionStatus::Extracting
        {
            meta.status = ImportSessionStatus::Interrupted;
            meta.error = Some(message);
            meta.updated_at = now_unix_ms();
        }
    })
    .await
    {
        log_upload(
            state,
            "warn",
            "INTERNAL",
            format!("failed to mark upload session interrupted: {error}"),
        );
    }
}

// 统一写系统日志的 import.upload 事件。
pub(super) fn log_upload(state: &ServerState, level: &str, result: &str, message: String) {
    state.logger().log_system(
        level,
        None,
        None,
        "import.upload",
        result,
        Some(message.as_str()),
    );
}

// 构造 JSON 响应并带 no-store，避免上传接口结果被缓存。
pub(super) fn json_response(status: StatusCode, body: Value) -> Response {
    let bytes = match serde_json::to_vec(&body) {
        Ok(value) => value,
        Err(_) => b"{}".to_vec(),
    };
    json_bytes_response(status, bytes)
}

// 构造宿主错误结构（code + message）响应。
pub(super) fn error_response(code: ErrorCode, message: impl Into<String>) -> Response {
    let host_error = HostError::new(code, message);
    let bytes = match serde_json::to_vec(&host_error) {
        Ok(value) => value,
        Err(_) => b"{\"code\":\"INTERNAL\",\"message\":\"failed to encode error\"}".to_vec(),
    };
    json_bytes_response(status_for_code(code), bytes)
}

// 统一的 JSON 字节响应：设置状态码、内容类型与 no-store。
pub(super) fn json_bytes_response(status: StatusCode, bytes: Vec<u8>) -> Response {
    let mut response = Response::new(Body::from(bytes));
    *response.status_mut() = status;
    response.headers_mut().insert(
        CONTENT_TYPE,
        axum::http::HeaderValue::from_static("application/json; charset=utf-8"),
    );
    response.headers_mut().insert(
        CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

// 把内部分发错误收口成 HTTP 响应，保留标准错误码。
pub(super) fn error_response_from(error: anyhow::Error) -> Response {
    let host_error = cogx_core::host_error_from(error);
    error_response(host_error.code, host_error.message)
}

// 错误码到 HTTP 状态码的映射，供上传接口统一使用。
pub(super) fn status_for_code(code: ErrorCode) -> StatusCode {
    match code {
        ErrorCode::PermissionDenied => StatusCode::UNAUTHORIZED,
        ErrorCode::NotFound => StatusCode::NOT_FOUND,
        ErrorCode::InvalidArgument
        | ErrorCode::ShortcutInvalid
        | ErrorCode::ShortcutModifierRequired
        | ErrorCode::ShortcutReserved
        | ErrorCode::ShortcutDuplicate
        | ErrorCode::ShortcutEventInvalid
        | ErrorCode::ShortcutLimitExceeded => StatusCode::BAD_REQUEST,
        ErrorCode::NotSupported => StatusCode::METHOD_NOT_ALLOWED,
        ErrorCode::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        ErrorCode::TooMany | ErrorCode::RateLimited => StatusCode::TOO_MANY_REQUESTS,
        ErrorCode::Timeout => StatusCode::REQUEST_TIMEOUT,
        ErrorCode::Disconnected | ErrorCode::NetworkError | ErrorCode::Internal => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}
