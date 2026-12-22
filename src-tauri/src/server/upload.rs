//! 源码导入的 HTTP 流式上传：把字节写入全局缓存区并维护 `meta.json`。
//!
//! 仅宿主域且携带宿主令牌的请求可用；不设大小上限，内存占用不随文件增长。
//! 上传与导入分离：本模块只负责落缓存与状态记录，解压与导入走宿主 WS 方法。

use std::sync::Arc;

use axum::Extension;
use axum::extract::Query;
use axum::extract::Request;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::CONTENT_LENGTH;
use axum::response::Response;
use cogx_core::contract::ErrorCode;
use cogx_core::file::resolve_within_root;
use cogx_core::file::validate_relative_path;
use cogx_core::import::ImportKind;
use cogx_core::import::ImportSessionStatus;
use cogx_core::import::StaleSessionOutcome;
use cogx_core::import::content_dir;
use cogx_core::import::create_session;
use cogx_core::import::load_session_meta;
use cogx_core::import::raw_file_path;
use cogx_core::import::scan_stale_sessions;
use cogx_core::import::validate_source_name;
use cogx_core::import::validate_staging_id;
use cogx_core::time::now_unix_ms;
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;
use tokio::io::AsyncWriteExt;

use super::auth::HostRoute;
use crate::state::ServerState;

mod support;

use support::error_response;
use support::error_response_from;
use support::json_response;

// 通过文件层创建上传目标文件，再交给 tokio 异步写入；文件句柄创建走阻塞线程。
async fn open_upload_file(path: &std::path::Path) -> std::io::Result<tokio::fs::File> {
    let owned = path.to_path_buf();
    let file = tokio::task::spawn_blocking(move || cogx_fs::create_file(&owned))
        .await
        .map_err(std::io::Error::other)??;
    Ok(tokio::fs::File::from_std(file))
}

// 通过文件层递归创建上传目录。
async fn create_upload_dir(path: &std::path::Path) -> std::io::Result<()> {
    let owned = path.to_path_buf();
    tokio::task::spawn_blocking(move || cogx_fs::create_dir_all(&owned))
        .await
        .map_err(std::io::Error::other)?
}
use support::log_upload;
use support::mark_session_interrupted;
use support::mutate_session_meta;
use support::require_host_auth;
use support::require_host_route;

/// `POST /__cogxapi/import/upload` 查询参数：kind 为 zip 或 html，name 为源文件名。
#[derive(Debug, Deserialize)]
pub struct SingleUploadQuery {
    kind: String,
    name: String,
}

/// `POST /__cogxapi/import/begin` 查询参数：name 为上传文件夹名。
#[derive(Debug, Deserialize)]
pub struct BeginDirectoryQuery {
    name: String,
}

/// `PUT /__cogxapi/import/file` 查询参数：会话 ID 与文件夹内相对路径。
#[derive(Debug, Deserialize)]
pub struct PutFileQuery {
    staging_id: String,
    path: String,
}

/// 单文件流式上传（zip 或单个 HTML）：落盘后更新会话状态并返回 staging_id。
pub async fn upload_single(
    State(state): State<Arc<ServerState>>,
    Extension(route): Extension<HostRoute>,
    Query(query): Query<SingleUploadQuery>,
    request: Request,
) -> Response {
    if let Err(response) = require_host_route(&route) {
        return response;
    }
    if let Err(response) = require_host_auth(&state, request.headers()) {
        return response;
    }
    let kind = match query.kind.as_str() {
        "zip" => ImportKind::Zip,
        "html" => ImportKind::Html,
        other => {
            return error_response(
                ErrorCode::InvalidArgument,
                format!("unsupported import kind: {other}"),
            );
        }
    };
    let source_name = match validate_source_name(&query.name) {
        Ok(value) => value,
        Err(error) => return error_response_from(error),
    };
    let declared = request
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    let now = now_unix_ms();
    let (staging_id, meta) =
        match create_session(&state.import_root, kind, &source_name, declared, now) {
            Ok(value) => value,
            Err(error) => {
                log_upload(
                    &state,
                    "error",
                    "FAILED",
                    format!("kind={} name={source_name} error={error}", kind.as_str()),
                );
                return error_response_from(error);
            }
        };
    log_upload(
        &state,
        "info",
        "STARTED",
        format!(
            "kind={} name={source_name} staging={staging_id}",
            kind.as_str()
        ),
    );
    let raw_path = match raw_file_path(&state.import_root, &staging_id, kind) {
        Ok(Some(value)) => value,
        Ok(None) => {
            return error_response(ErrorCode::Internal, "missing staging raw file path");
        }
        Err(error) => return error_response_from(error),
    };
    let mut file = match open_upload_file(&raw_path).await {
        Ok(value) => value,
        Err(error) => {
            let message = format!("failed to create upload file: {error}");
            mark_session_interrupted(&state, &staging_id, &message);
            log_upload(
                &state,
                "error",
                "FAILED",
                format!(
                    "kind={} name={} staging={} error={message}",
                    kind.as_str(),
                    meta.source_name,
                    staging_id
                ),
            );
            return error_response(ErrorCode::Internal, message);
        }
    };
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
    if let Some(message) = stream_failure {
        // 上传中断不删缓存文件，只更新状态并记日志，由缓存管理手动清理。
        mark_session_interrupted(&state, &staging_id, &message);
        log_upload(
            &state,
            "warn",
            "ABORTED",
            format!(
                "kind={} name={} staging={} bytes={received} error={message}",
                kind.as_str(),
                meta.source_name,
                staging_id
            ),
        );
        return error_response(ErrorCode::InvalidArgument, message);
    }
    let next_status = if kind == ImportKind::Zip {
        ImportSessionStatus::Uploaded
    } else {
        ImportSessionStatus::Extracted
    };
    let updated = match mutate_session_meta(&state, &staging_id, |meta| {
        meta.size_bytes = received;
        meta.file_count = 1;
        meta.status = next_status;
        meta.error = None;
        meta.updated_at = now_unix_ms();
    }) {
        Ok(value) => value,
        Err(error) => {
            log_upload(
                &state,
                "error",
                "FAILED",
                format!(
                    "kind={} name={} staging={} error={error}",
                    kind.as_str(),
                    meta.source_name,
                    staging_id
                ),
            );
            return error_response_from(error);
        }
    };
    log_upload(
        &state,
        "info",
        "COMPLETED",
        format!(
            "kind={} name={} staging={} bytes={received}",
            kind.as_str(),
            updated.source_name,
            staging_id
        ),
    );
    json_response(
        StatusCode::OK,
        json!({ "staging_id": staging_id, "status": updated.status.as_str() }),
    )
}

/// 开始一次文件夹上传会话：创建暂存目录并返回 staging_id。
pub async fn begin_directory(
    State(state): State<Arc<ServerState>>,
    Extension(route): Extension<HostRoute>,
    Query(query): Query<BeginDirectoryQuery>,
    request: Request,
) -> Response {
    if let Err(response) = require_host_route(&route) {
        return response;
    }
    if let Err(response) = require_host_auth(&state, request.headers()) {
        return response;
    }
    let source_name = match validate_source_name(&query.name) {
        Ok(value) => value,
        Err(error) => return error_response_from(error),
    };
    let now = now_unix_ms();
    let (staging_id, _meta) = match create_session(
        &state.import_root,
        ImportKind::Directory,
        &source_name,
        None,
        now,
    ) {
        Ok(value) => value,
        Err(error) => {
            log_upload(
                &state,
                "error",
                "FAILED",
                format!("kind=directory name={source_name} error={error}"),
            );
            return error_response_from(error);
        }
    };
    log_upload(
        &state,
        "info",
        "STARTED",
        format!("kind=directory name={source_name} staging={staging_id}"),
    );
    json_response(StatusCode::OK, json!({ "staging_id": staging_id }))
}

/// 向文件夹上传会话写入单个文件（相对路径由查询参数给出）。
pub async fn put_directory_file(
    State(state): State<Arc<ServerState>>,
    Extension(route): Extension<HostRoute>,
    Query(query): Query<PutFileQuery>,
    request: Request,
) -> Response {
    if let Err(response) = require_host_route(&route) {
        return response;
    }
    if let Err(response) = require_host_auth(&state, request.headers()) {
        return response;
    }
    if let Err(error) = validate_staging_id(&query.staging_id) {
        return error_response_from(error);
    }
    let validated_path = match validate_relative_path(&query.path) {
        Ok(value) => value,
        Err(error) => return error_response_from(error),
    };
    // 保留路径不允许进入插件目录，在上传阶段直接拒绝。
    let reserved = validated_path
        .split('/')
        .any(|segment| segment == "__cogxapi");
    if reserved {
        return error_response(
            ErrorCode::InvalidArgument,
            "path uses reserved __cogxapi segment",
        );
    }
    let meta = match load_session_meta(&state.import_root, &query.staging_id) {
        Ok(value) => value,
        Err(error) => return error_response_from(error),
    };
    if meta.kind != ImportKind::Directory {
        return error_response(
            ErrorCode::InvalidArgument,
            "import session is not a directory upload",
        );
    }
    if meta.status != ImportSessionStatus::Uploading {
        return error_response(
            ErrorCode::InvalidArgument,
            "import session is not accepting uploads",
        );
    }
    let content = match content_dir(&state.import_root, &query.staging_id) {
        Ok(value) => value,
        Err(error) => return error_response_from(error),
    };
    let target = match resolve_within_root(&content, &validated_path) {
        Ok(value) => value,
        Err(error) => return error_response_from(error),
    };
    if let Some(parent) = target.parent()
        && let Err(error) = create_upload_dir(parent).await
    {
        let message = format!("failed to create upload directory: {error}");
        return error_response(ErrorCode::Internal, message);
    }
    let mut file = match open_upload_file(&target).await {
        Ok(value) => value,
        Err(error) => {
            return error_response(
                ErrorCode::Internal,
                format!("failed to create upload file: {error}"),
            );
        }
    };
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
    if let Some(message) = stream_failure {
        mark_session_interrupted(&state, &query.staging_id, &message);
        let file_name = validated_path.rsplit('/').next().unwrap_or(&validated_path);
        log_upload(
            &state,
            "warn",
            "ABORTED",
            format!(
                "kind=directory name={} staging={} file={file_name} bytes={received} error={message}",
                meta.source_name, query.staging_id
            ),
        );
        return error_response(ErrorCode::InvalidArgument, message);
    }
    let updated = match mutate_session_meta(&state, &query.staging_id, |meta| {
        meta.size_bytes = meta.size_bytes.saturating_add(received);
        meta.file_count = meta.file_count.saturating_add(1);
        meta.updated_at = now_unix_ms();
    }) {
        Ok(value) => value,
        Err(error) => return error_response_from(error),
    };
    json_response(
        StatusCode::OK,
        json!({
            "staging_id": query.staging_id,
            "size_bytes": updated.size_bytes,
            "file_count": updated.file_count,
        }),
    )
}

/// 启动时扫描导入缓存区：只把被退出打断的会话标记为 `interrupted` 并写日志，不删除缓存文件。
pub(crate) fn log_stale_sessions(state: &ServerState) {
    match scan_stale_sessions(&state.import_root, now_unix_ms()) {
        Ok(outcomes) => {
            for outcome in outcomes {
                match outcome {
                    StaleSessionOutcome::Interrupted {
                        staging_id,
                        kind,
                        source_name,
                        size_bytes,
                    } => {
                        state.logger().log_system(
                            "warn",
                            None,
                            None,
                            "import.upload",
                            "INTERRUPTED",
                            Some(
                                format!(
                                    "kind={} name={} staging={} bytes={}",
                                    kind.as_str(),
                                    source_name,
                                    staging_id,
                                    size_bytes
                                )
                                .as_str(),
                            ),
                        );
                    }
                    StaleSessionOutcome::Corrupted { staging_id } => {
                        state.logger().log_system(
                            "warn",
                            None,
                            None,
                            "import.upload",
                            "CORRUPTED",
                            Some(format!("staging={staging_id}").as_str()),
                        );
                    }
                }
            }
        }
        Err(error) => {
            state.logger().log_system(
                "warn",
                None,
                None,
                "import.upload",
                "SCAN_FAILED",
                Some(error.to_string().as_str()),
            );
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::support::status_for_code;
    use axum::http::StatusCode;
    use cogx_core::contract::ErrorCode;

    // 覆盖：错误码映射到稳定 HTTP 状态码。
    #[test]
    fn maps_error_codes_to_http_status() {
        assert_eq!(
            status_for_code(ErrorCode::PermissionDenied),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(status_for_code(ErrorCode::NotFound), StatusCode::NOT_FOUND);
        assert_eq!(
            status_for_code(ErrorCode::InvalidArgument),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            status_for_code(ErrorCode::Internal),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }
}
