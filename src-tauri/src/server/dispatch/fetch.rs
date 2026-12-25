// cogx.fetch 出网代发：按双重授权（meta 声明 + 用户放行）校验主机，逐跳校验重定向。

use std::collections::HashMap;
use std::time::Duration;

use axum::http::HeaderName;
use axum::http::HeaderValue;
use cogx_core::CogxError;
use cogx_core::contract::AuthRecord;
use cogx_core::contract::DEFAULT_FETCH_TIMEOUT_MS;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::FETCH_GLOBAL_CONCURRENCY;
use cogx_core::contract::FETCH_PLUGIN_CONCURRENCY;
use cogx_core::contract::FETCH_PLUGIN_QUEUE;
use cogx_core::contract::FORBIDDEN_FETCH_REQUEST_HEADERS;
use cogx_core::contract::MAX_FETCH_REDIRECTS;
use cogx_core::contract::MAX_FETCH_RESPONSE_BYTES;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::time::now_unix_ms;
use reqwest::Method;
use reqwest::Url;
use reqwest::redirect::Policy;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::DispatchOutput;
use crate::state::ServerState;

#[derive(Debug, Deserialize)]
struct FetchParams {
    url: String,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    headers: Option<HashMap<String, String>>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    body_type: Option<String>,
    #[serde(default)]
    timeout: Option<u64>,
}

// 解析后的出网调用参数。
struct ParsedFetch {
    url: String,
    method: Method,
    headers: Vec<(HeaderName, HeaderValue)>,
    body: Option<Vec<u8>>,
    timeout_ms: u64,
}

/// `fetch` 方法分派：校验参数、网络白名单与授权后发起请求，响应体原样走二进制载荷返回。
pub(super) async fn handle_fetch(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    auth: &AuthRecord,
    params: Value,
    payload: &[u8],
) -> anyhow::Result<DispatchOutput> {
    let parsed = parse_fetch_request(params, payload)?;
    let url = Url::parse(&parsed.url)
        .map_err(|error| CogxError::invalid_argument(format!("invalid fetch url: {error}")))?;
    check_scheme(&url)?;
    let (host, port) = normalized_target(&url)?;
    let allowed_hosts = build_allowed_hosts(state, workspace_id, plugin_id, auth).await?;
    if !host_allowed(&allowed_hosts, &host, port) {
        return Err(permission_denied("network host is not authorized"));
    }
    let timeout_ms = parsed.timeout_ms;
    let gate_workspace = workspace_id.clone();
    let gate_plugin = plugin_id.clone();
    let gate = state
        .core
        .call(move |core| core.prepare_fetch_gate(&gate_workspace, &gate_plugin))
        .await?;
    let _permit = match gate.acquire().await {
        Ok(permit) => permit,
        Err(error) => {
            if let Some(cogx) = error.downcast_ref::<CogxError>()
                && cogx.code == ErrorCode::RateLimited
            {
                // 并发/排队/全局拒绝共用同一个 60 秒日志窗口，窗口内只在首次拒绝时记一条。
                let log_workspace = workspace_id.clone();
                let log_plugin = plugin_id.clone();
                let detail = format!(
                    "concurrency limit={} queue={} global={}",
                    FETCH_PLUGIN_CONCURRENCY, FETCH_PLUGIN_QUEUE, FETCH_GLOBAL_CONCURRENCY
                );
                state
                    .core
                    .call(move |core| {
                        let first_in_window = core.claim_fetch_rate_limit_log(
                            &log_workspace,
                            &log_plugin,
                            now_unix_ms(),
                        );
                        core.log_rate_limited(
                            &log_workspace,
                            &log_plugin,
                            "fetch",
                            detail.as_str(),
                            first_in_window,
                        );
                    })
                    .await?;
            }
            return Err(error);
        }
    };
    let proxy = state
        .core
        .call(|core| core.settings().get().network_proxy)
        .await?;
    let fetch_future = run_fetch(parsed, url, allowed_hosts, proxy);
    let result = if timeout_ms > 0 {
        match tokio::time::timeout(Duration::from_millis(timeout_ms), fetch_future).await {
            Ok(value) => value,
            Err(_) => {
                return Err(CogxError::new(ErrorCode::Timeout, "fetch request timed out").into());
            }
        }
    } else {
        fetch_future.await
    }?;
    Ok(result)
}

// 校验并解析入参：方法、头、载荷互斥与超时值。
fn parse_fetch_request(params: Value, payload: &[u8]) -> anyhow::Result<ParsedFetch> {
    let raw: FetchParams = serde_json::from_value(params)
        .map_err(|error| CogxError::invalid_argument(format!("invalid fetch params: {error}")))?;
    let method_text = raw.method.unwrap_or_else(|| "GET".to_string());
    let method = Method::from_bytes(method_text.trim().as_bytes())
        .map_err(|_| CogxError::invalid_argument(format!("invalid fetch method: {method_text}")))?;

    let mut headers: Vec<(HeaderName, HeaderValue)> = Vec::new();
    if let Some(map) = raw.headers {
        for (name, value) in map {
            let lower = name.trim().to_ascii_lowercase();
            if FORBIDDEN_FETCH_REQUEST_HEADERS.contains(&lower.as_str()) {
                return Err(CogxError::invalid_argument(format!(
                    "forbidden fetch request header: {lower}"
                ))
                .into());
            }
            let header_name = HeaderName::from_bytes(lower.as_bytes()).map_err(|_| {
                CogxError::invalid_argument(format!("invalid fetch header name: {name}"))
            })?;
            let header_value = HeaderValue::from_str(&value).map_err(|_| {
                CogxError::invalid_argument(format!("invalid fetch header value for {name}"))
            })?;
            headers.push((header_name, header_value));
        }
    }

    let body_type = raw.body_type.as_deref().unwrap_or("text");
    let body = match body_type {
        "binary" => {
            if raw.body.is_some() {
                return Err(CogxError::invalid_argument(
                    "fetch binary body must use binary payload",
                )
                .into());
            }
            Some(payload.to_vec())
        }
        "text" => {
            if !payload.is_empty() {
                return Err(CogxError::invalid_argument(
                    "fetch text body must not carry binary payload",
                )
                .into());
            }
            raw.body.map(|text| text.into_bytes())
        }
        other => {
            return Err(CogxError::invalid_argument(format!(
                "unsupported fetch body_type: {other}"
            ))
            .into());
        }
    };
    let timeout_ms = raw.timeout.unwrap_or(DEFAULT_FETCH_TIMEOUT_MS);
    Ok(ParsedFetch {
        url: raw.url,
        method,
        headers,
        body,
        timeout_ms,
    })
}

// 出网协议只允许 http/https；其它协议一律参数错误。
fn check_scheme(url: &Url) -> anyhow::Result<()> {
    match url.scheme() {
        "http" | "https" => Ok(()),
        other => {
            Err(CogxError::invalid_argument(format!("unsupported fetch scheme: {other}")).into())
        }
    }
}

// 取规范化目标主机与有效端口（协议默认端口参与匹配）；缺失或非法主机名视为参数错误。
fn normalized_target(url: &Url) -> anyhow::Result<(String, Option<u16>)> {
    let Some(host) = url.host_str() else {
        return Err(CogxError::invalid_argument("fetch url has no host").into());
    };
    let Some(normalized) = cogx_core::validation::normalize_network_host(host) else {
        return Err(CogxError::invalid_argument("fetch url has an invalid host").into());
    };
    Ok((normalized, url.port_or_known_default()))
}

// 判断目标主机与端口是否命中任意一条已授权的网络项。
fn host_allowed(allowed_hosts: &[String], host: &str, port: Option<u16>) -> bool {
    for allowed in allowed_hosts {
        if cogx_core::validation::network_host_matches(allowed, host, port) {
            return true;
        }
    }
    false
}

// 计算允许访问的主机集合：meta.permissions.network 声明与用户授权表的交集。
async fn build_allowed_hosts(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    auth: &AuthRecord,
) -> anyhow::Result<Vec<String>> {
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let granted_hosts = auth.network.clone();
    let allowed = state
        .core
        .call(move |core| -> anyhow::Result<Vec<String>> {
            let runtime = core.workspace_runtime(&workspace_id)?;
            let scanned = match runtime.scanned_plugin(&plugin_id) {
                Some(value) => value,
                None => return Err(CogxError::not_found("plugin is not installed").into()),
            };
            let mut granted: Vec<String> = Vec::new();
            for host in &granted_hosts {
                if let Some(normalized) = cogx_core::validation::normalize_network_host(host) {
                    granted.push(normalized);
                }
            }
            let mut allowed: Vec<String> = Vec::new();
            for declared in &scanned.meta.permissions.network {
                let Some(host) = cogx_core::validation::normalize_network_host(&declared.host)
                else {
                    continue;
                };
                if allowed.contains(&host) {
                    continue;
                }
                // 必须同时出现在用户放行清单里，缺一不可。
                if granted.contains(&host) {
                    allowed.push(host);
                }
            }
            Ok(allowed)
        })
        .await??;
    Ok(allowed)
}

// 发起请求并逐跳校验重定向；返回状态、响应头与原始响应体。
async fn run_fetch(
    parsed: ParsedFetch,
    initial_url: Url,
    allowed_hosts: Vec<String>,
    proxy: Option<String>,
) -> anyhow::Result<DispatchOutput> {
    let mut url = initial_url;
    let mut method = parsed.method;
    let mut body: Option<Vec<u8>> = parsed.body;
    for hop in 0..=MAX_FETCH_REDIRECTS {
        if hop > 0 {
            check_redirect_target(&url, &allowed_hosts)?;
        }
        // 每跳重建客户端：避免重定向响应残留状态污染连接池；配置代理时统一走代理。
        let client = build_fetch_client(proxy.as_deref())?;
        let mut builder = client.request(method.clone(), url.clone());
        for (name, value) in &parsed.headers {
            builder = builder.header(name, value);
        }
        if let Some(bytes) = &body {
            builder = builder.body(bytes.clone());
        }
        let mut response = builder.send().await.map_err(map_network_error)?;
        let status = response.status();
        if is_redirect_status(status.as_u16()) {
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .map(|value| value.to_string());
            if let Some(location) = location {
                if hop == MAX_FETCH_REDIRECTS {
                    return Err(
                        CogxError::new(ErrorCode::NetworkError, "too many redirects").into(),
                    );
                }
                url = url.join(&location).map_err(|error| {
                    CogxError::new(
                        ErrorCode::NetworkError,
                        format!("invalid redirect location: {error}"),
                    )
                })?;
                // 排空重定向响应体，避免耗尽连接池复用半截连接。
                while let Ok(Some(chunk)) = response.chunk().await {
                    if chunk.is_empty() {
                        break;
                    }
                }
                // 303 或 301/302 且原方法非 GET/HEAD 时改为 GET 并丢弃请求体。
                if status.as_u16() == 303
                    || (matches!(status.as_u16(), 301 | 302)
                        && method != Method::GET
                        && method != Method::HEAD)
                {
                    method = Method::GET;
                    body = None;
                }
                continue;
            }
        }
        return read_response(response, status.as_u16()).await;
    }
    Err(CogxError::new(ErrorCode::NetworkError, "too many redirects").into())
}

// 构造单次请求的 HTTP 客户端：不自动跟随重定向，配置了网络代理时统一走代理。
fn build_fetch_client(proxy: Option<&str>) -> anyhow::Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder().redirect(Policy::none());
    if let Some(raw) = proxy
        && !raw.trim().is_empty()
    {
        let configured = reqwest::Proxy::all(raw).map_err(|error| {
            CogxError::new(
                ErrorCode::NetworkError,
                format!("invalid network proxy: {error}"),
            )
        })?;
        builder = builder.proxy(configured);
    }
    builder.build().map_err(|error| {
        CogxError::new(
            ErrorCode::NetworkError,
            format!("failed to build http client: {error}"),
        )
        .into()
    })
}

// 校验重定向新目标：协议必须 http/https，主机与端口必须仍在允许集合内。
fn check_redirect_target(url: &Url, allowed_hosts: &[String]) -> anyhow::Result<()> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(permission_denied("redirect target scheme is not allowed"));
    }
    let Ok((host, port)) = normalized_target(url) else {
        return Err(permission_denied("redirect target host is not authorized"));
    };
    if !host_allowed(allowed_hosts, &host, port) {
        return Err(permission_denied("redirect target host is not authorized"));
    }
    Ok(())
}

// 读取响应：先按 Content-Length 预判，再流式累计并限制 32 MB。
async fn read_response(
    mut response: reqwest::Response,
    status: u16,
) -> anyhow::Result<DispatchOutput> {
    if let Some(length) = response.content_length()
        && length > MAX_FETCH_RESPONSE_BYTES
    {
        return Err(CogxError::too_large("fetch response exceeds 32 MB").into());
    }
    let mut headers: HashMap<String, String> = HashMap::new();
    for (name, value) in response.headers() {
        let key = name.as_str().to_ascii_lowercase();
        // 不向插件暴露 Set-Cookie；其余响应头按小写名合并返回。
        if key == "set-cookie" {
            continue;
        }
        let Ok(text) = value.to_str() else {
            continue;
        };
        match headers.get_mut(&key) {
            Some(existing) => {
                existing.push_str(", ");
                existing.push_str(text);
            }
            None => {
                headers.insert(key, text.to_string());
            }
        }
    }
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(map_network_error)? {
        if body.len().saturating_add(chunk.len()) as u64 > MAX_FETCH_RESPONSE_BYTES {
            return Err(CogxError::too_large("fetch response exceeds 32 MB").into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(DispatchOutput {
        result: json!({ "status": status, "headers": headers }),
        payload: Some(body),
    })
}

fn is_redirect_status(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn permission_denied(message: &str) -> anyhow::Error {
    CogxError::new(ErrorCode::PermissionDenied, message).into()
}

fn map_network_error(error: reqwest::Error) -> anyhow::Error {
    if error.is_timeout() {
        return CogxError::new(ErrorCode::Timeout, "fetch request timed out").into();
    }
    CogxError::new(
        ErrorCode::NetworkError,
        format!("fetch request failed: {error}"),
    )
    .into()
}
