use super::HostPage;
use super::host_page_allowed;
use super::host_window_matches_page;
use super::query_param;
use super::replace_path;
use super::resolve_host_page_target;
use super::with_policy;
use axum::body::Body;
use axum::http::Request;
use axum::response::Response;
use cogx_core::contract::PresetId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::HostCapability;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;

// 覆盖：宿主 HTML 只放行 7 个入口，非 HTML 资源全部放行，未知页面拒绝。
#[test]
fn host_page_whitelist_allows_seven_entries_and_assets() {
    for page in [
        "index.html",
        "workspace.html",
        "dock.html",
        "presets.html",
        "file.html",
        "detail.html",
        "dialog.html",
        "assets/app.js",
        "nested/style.css",
    ] {
        assert!(host_page_allowed(page), "should allow {page}");
    }
    assert!(!host_page_allowed("control.html"));
    assert!(!host_page_allowed("other.html"));
}

// 覆盖：页面目标按查询参数推导令牌标签与工作区/预设定位。
#[test]
fn resolves_host_page_targets() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let preset_id = PresetId::parse("p-00")?;
    assert_eq!(
        resolve_host_page_target("index.html", None).map(|target| target.window_label),
        Some("control".to_string())
    );
    let workspace = resolve_host_page_target("workspace.html", Some("workspace=w-00"))
        .ok_or_else(|| anyhow::anyhow!("missing workspace target"))?;
    assert_eq!(workspace.page, HostPage::Workspace);
    assert_eq!(workspace.window_label, "workspace-w-00");
    assert_eq!(workspace.workspace_id, Some(workspace_id.clone()));
    let dock = resolve_host_page_target("dock.html", Some("workspace=w-00"))
        .ok_or_else(|| anyhow::anyhow!("missing dock target"))?;
    assert_eq!(dock.window_label, "dock-w-00");
    let presets = resolve_host_page_target("presets.html", Some("workspace=w-00&preset=p-00"))
        .ok_or_else(|| anyhow::anyhow!("missing presets target"))?;
    assert_eq!(presets.window_label, "preset-w-00-p-00");
    assert_eq!(presets.preset_id, Some(preset_id));
    assert_eq!(
        resolve_host_page_target("workspace.html", Some("window_label=workspace-w-00")),
        None
    );
    assert_eq!(resolve_host_page_target("dialog.html", None), None);
    assert_eq!(
        resolve_host_page_target("dialog.html", Some("window_label=notify-n-1"))
            .map(|target| target.window_label),
        Some("notify-n-1".to_string())
    );
    let file = resolve_host_page_target(
        "file.html",
        Some("workspace=w-00&path=page.html&window_label=file-w-00-abc"),
    )
    .ok_or_else(|| anyhow::anyhow!("missing file target"))?;
    assert_eq!(file.page, HostPage::File);
    assert_eq!(file.window_label, "file-w-00-abc");
    assert_eq!(file.workspace_id, Some(workspace_id.clone()));
    let detail = resolve_host_page_target(
        "detail.html",
        Some("workspace=w-00&kind=plugin&target=local.demo&window_label=detail-w-00-plugin-abc"),
    )
    .ok_or_else(|| anyhow::anyhow!("missing detail target"))?;
    assert_eq!(detail.page, HostPage::Detail);
    assert_eq!(detail.window_label, "detail-w-00-plugin-abc");
    assert_eq!(detail.workspace_id, Some(workspace_id));
    assert_eq!(
        resolve_host_page_target("file.html", Some("workspace=w-00")),
        None
    );
    assert_eq!(
        resolve_host_page_target("detail.html", Some("workspace=w-00")),
        None
    );
    Ok(())
}

// 覆盖：窗口令牌身份必须与页面类型、工作区、预设和标签匹配。
#[test]
fn checks_window_tokens_against_host_pages() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let preset_id = PresetId::parse("p-00")?;
    let control = TokenIdentity::control("control".to_string());
    let workspace = TokenIdentity::host_window(
        "workspace-w-00".to_string(),
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    );
    let dock = TokenIdentity::host_capability(
        HostCapability::Dock,
        WindowKind::Dock,
        Some("dock-w-00".to_string()),
        workspace_id.clone(),
        false,
    );
    let preset = TokenIdentity::host_capability(
        HostCapability::Preset(preset_id),
        WindowKind::Presets,
        Some("preset-w-00-p-00".to_string()),
        workspace_id,
        false,
    );
    let notify = TokenIdentity::host_window(
        "notify-n-1".to_string(),
        WindowKind::DialogNotify,
        None,
        Some("n-1".to_string()),
    );
    let auth = TokenIdentity::host_window(
        "auth-w-00-local-pet".to_string(),
        WindowKind::DialogAuth,
        Some(WorkspaceId::parse("w-00")?),
        Some("local.pet".to_string()),
    );
    let control_target = resolve_host_page_target("index.html", None)
        .ok_or_else(|| anyhow::anyhow!("missing control target"))?;
    assert!(host_window_matches_page(&control_target, &control));
    assert!(!host_window_matches_page(&control_target, &workspace));

    let workspace_target = resolve_host_page_target("workspace.html", Some("workspace=w-00"))
        .ok_or_else(|| anyhow::anyhow!("missing workspace target"))?;
    assert!(host_window_matches_page(&workspace_target, &workspace));
    assert!(!host_window_matches_page(&workspace_target, &control));

    let dock_target = resolve_host_page_target("dock.html", Some("workspace=w-00"))
        .ok_or_else(|| anyhow::anyhow!("missing dock target"))?;
    assert!(host_window_matches_page(&dock_target, &dock));
    assert!(!host_window_matches_page(&dock_target, &workspace));

    let preset_target =
        resolve_host_page_target("presets.html", Some("workspace=w-00&preset=p-00"))
            .ok_or_else(|| anyhow::anyhow!("missing presets target"))?;
    assert!(host_window_matches_page(&preset_target, &preset));
    assert!(!host_window_matches_page(&preset_target, &dock));

    let notify_target = resolve_host_page_target("dialog.html", Some("window_label=notify-n-1"))
        .ok_or_else(|| anyhow::anyhow!("missing notify target"))?;
    assert!(host_window_matches_page(&notify_target, &notify));
    assert!(!host_window_matches_page(&notify_target, &control));

    let auth_target = resolve_host_page_target(
        "dialog.html",
        Some("type=auth&window_label=auth-w-00-local-pet"),
    )
    .ok_or_else(|| anyhow::anyhow!("missing auth target"))?;
    assert!(host_window_matches_page(&auth_target, &auth));

    let file_target = resolve_host_page_target(
        "file.html",
        Some("workspace=w-00&window_label=file-w-00-abc"),
    )
    .ok_or_else(|| anyhow::anyhow!("missing file target"))?;
    let file_token = TokenIdentity::host_window(
        "file-w-00-abc".to_string(),
        WindowKind::FilePreview,
        Some(WorkspaceId::parse("w-00")?),
        None,
    );
    assert!(host_window_matches_page(&file_target, &file_token));
    assert!(!host_window_matches_page(&file_target, &workspace));
    let detail_target = resolve_host_page_target(
        "detail.html",
        Some("workspace=w-00&window_label=detail-w-00-plugin-abc"),
    )
    .ok_or_else(|| anyhow::anyhow!("missing detail target"))?;
    let detail_token = TokenIdentity::host_window(
        "detail-w-00-plugin-abc".to_string(),
        WindowKind::Detail,
        Some(WorkspaceId::parse("w-00")?),
        None,
    );
    assert!(host_window_matches_page(&detail_target, &detail_token));
    assert!(!host_window_matches_page(&detail_target, &file_token));
    Ok(())
}

// 覆盖：查询参数百分号解码与边界输入。
#[test]
fn parses_query_parameters() {
    assert_eq!(
        query_param(Some("a=1&label=workspace%2Dw%2D00"), "label").as_deref(),
        Some("workspace-w-00")
    );
    assert_eq!(query_param(None, "label"), None);
    assert_eq!(
        query_param(Some("flag&label="), "label").as_deref(),
        Some("")
    );
}

// 覆盖：根路径重写为 index.html 并丢弃原查询串。
#[test]
fn replace_path_rewrites_request_uri() -> anyhow::Result<()> {
    let mut request = Request::builder().uri("/?from=test").body(Body::empty())?;
    replace_path(&mut request, "/index.html");
    assert_eq!(request.uri().path(), "/index.html");
    Ok(())
}

// 覆盖：附加 CSP 头时保留原响应状态码。
#[test]
fn with_policy_sets_csp_header_and_keeps_status() {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = axum::http::StatusCode::NOT_FOUND;
    let response = with_policy(response, "default-src 'self'");
    assert_eq!(response.status(), axum::http::StatusCode::NOT_FOUND);
    assert_eq!(
        response
            .headers()
            .get("content-security-policy")
            .and_then(|value| value.to_str().ok()),
        Some("default-src 'self'")
    );
}
