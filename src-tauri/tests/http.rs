// HTTP 集成测试：覆盖 Host 校验、首页注入、静态资源缓存/范围与保留路径拦截。

mod common;
use anyhow::Context;
use common::PLUGIN_INDEX;
use common::TempEnv;
use common::extract_bootstrap;
use common::http_request;
use std::fs;

// 覆盖：Host 校验、插件/宿主首页注入、静态资源与 304/206、保留路径全部拦截。
#[tokio::test]
async fn host_validation_static_injection_and_headers() -> anyhow::Result<()> {
    let env = TempEnv::create("http")?;
    let plugin_dir = env.add_plugin("pet", PLUGIN_INDEX)?;
    fs::create_dir_all(plugin_dir.join("assets"))?;
    fs::write(
        plugin_dir.join("assets").join("app.js"),
        "console.log('ok');",
    )?;
    fs::write(plugin_dir.join("assets").join("data.bin"), b"0123456789")?;
    let server = env.start().await?;
    let port = server.port;
    let plugin_host = format!("pet.local.w-00.localhost:{port}");
    let host_host = format!("cogx.localhost:{port}");

    // Host 不合法、多一段、缺失一律 400
    let response =
        http_request(port, "GET", Some(&format!("evil.example:{port}")), "/", &[]).await?;
    assert_eq!(response.status, 400);
    let extra = format!("pet.local.w-00.extra.localhost:{port}");
    let response = http_request(port, "GET", Some(&extra), "/", &[]).await?;
    assert_eq!(response.status, 400);
    let response = http_request(port, "GET", None, "/", &[]).await?;
    assert_eq!(response.status, 400);
    // 合法形态但未登记插件
    let unknown = format!("ghost.local.w-00.localhost:{port}");
    let response = http_request(port, "GET", Some(&unknown), "/", &[]).await?;
    assert_eq!(response.status, 404);
    // 未登记实例的插件域也不能拿到注入脚本
    let response =
        http_request(port, "GET", Some(&unknown), "/__plugin_api/inject.js", &[]).await?;
    assert_eq!(response.status, 404);

    // 插件首页把基础样式与引导数据注入 head 最前，主题样式仍留在 head 末尾
    let response = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(response.status, 200);
    let html = response.body_text()?;
    let head_open = html.find("<head>").context("head open missing")?;
    let base_link = html
        .find("name=\"cogx-base\"")
        .context("base style missing")?;
    let base_style = http_request(
        port,
        "GET",
        Some(&plugin_host),
        "/__plugin_api/cogx-base.css",
        &[],
    )
    .await?;
    assert_eq!(base_style.status, 200);
    assert_eq!(
        base_style.header("content-type"),
        Some("text/css; charset=utf-8")
    );
    assert!(base_style.body_text()?.contains("--background:#ffffff"));
    assert!(head_open < base_link);
    let bootstrap = extract_bootstrap(&html)?;
    assert_eq!(bootstrap["role"], "plugin");
    let token = match bootstrap["token"].as_str() {
        Some(value) => value,
        None => return Err(anyhow::anyhow!("missing token")),
    };
    assert_eq!(token.len(), 32);
    assert_eq!(
        bootstrap["ws_url"],
        format!("ws://cogx.localhost:{port}/__plugin_api/ws")
    );
    assert_eq!(bootstrap["instance"]["workspace_id"], "w-00");
    assert_eq!(bootstrap["instance"]["plugin_id"], "local.pet");
    assert_eq!(bootstrap["instance"]["source"], "local");
    assert_eq!(bootstrap["instance"]["plugin_name"], "pet");
    assert_eq!(bootstrap["instance"]["mode"], "dock");
    let bootstrap_index = html
        .find("cogx-bootstrap")
        .context("bootstrap not in html")?;
    let script_index = html
        .find("/__plugin_api/inject.js")
        .context("inject script not in html")?;
    let head_end = html.find("</head>").context("head end missing")?;
    assert!(base_link < bootstrap_index);
    assert!(bootstrap_index < script_index);
    assert!(script_index < head_end);
    let csp = response
        .header("content-security-policy")
        .context("missing csp")?;
    assert!(csp.contains("default-src 'self'"));
    assert!(csp.contains(&format!("connect-src 'self' ws://cogx.localhost:{port}")));
    assert!(csp.contains(&format!(
        "frame-ancestors 'self' http://cogx.localhost:{port}"
    )));
    assert!(!csp.contains("w-00.localhost"));
    assert!(csp.contains("form-action 'none'"));
    assert!(csp.contains("base-uri 'none'"));
    assert!(csp.contains("style-src 'self' 'unsafe-inline';"));
    assert!(csp.contains("img-src 'self' data: blob:;"));
    assert!(!csp.contains("https: http:"));
    assert_eq!(response.header("cache-control"), Some("no-store"));
    assert_eq!(response.header("referrer-policy"), Some("no-referrer"));
    assert!(response.header("access-control-allow-origin").is_none());

    // 用户授予 csp.static 后，同一插件页面恢复外部静态资源放行
    let host_token = env.host_token(port).await?;
    let host_url = format!("cogx.localhost:{port}");
    let mut host = common::connect_ws(port, &host_url).await?;
    let granted = common::request(
        &mut host,
        1,
        &host_token,
        "permission.save",
        serde_json::json!({
            "workspace_id": "w-00",
            "plugin_id": "local.pet",
            "record": { "csp": { "static": true } }
        }),
    )
    .await?;
    assert_eq!(granted["ok"], true);
    assert_eq!(granted["result"]["record"]["csp"]["static"], true);
    let response = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(response.status, 200);
    let csp = response
        .header("content-security-policy")
        .context("missing csp after grant")?;
    assert!(csp.contains("style-src 'self' 'unsafe-inline' https: http:;"));
    assert!(csp.contains("img-src 'self' data: blob: https: http:;"));
    assert!(csp.contains("media-src 'self' data: blob: https: http:;"));
    assert!(csp.contains("font-src 'self' data: blob: https: http:;"));

    // 静态资源、Range 与 CSP
    let response = http_request(port, "GET", Some(&plugin_host), "/assets/app.js", &[]).await?;
    assert_eq!(response.status, 200);
    assert_eq!(response.body_text()?, "console.log('ok');");
    assert!(
        response
            .header("content-type")
            .unwrap_or("")
            .contains("javascript")
    );
    assert!(response.header("content-security-policy").is_some());
    assert!(response.header("access-control-allow-origin").is_none());
    let etag = response.header("etag").context("missing etag")?.to_string();
    let response = http_request(
        port,
        "GET",
        Some(&plugin_host),
        "/assets/app.js",
        &[("If-None-Match", &etag)],
    )
    .await?;
    assert_eq!(response.status, 304);
    assert!(response.body.is_empty());

    let response = http_request(
        port,
        "GET",
        Some(&plugin_host),
        "/assets/data.bin",
        &[("Range", "bytes=2-5")],
    )
    .await?;
    assert_eq!(response.status, 206);
    assert_eq!(response.body, b"2345".to_vec());
    assert_eq!(response.header("content-range"), Some("bytes 2-5/10"));

    // 目录、越界、保留路径全部 404
    let response = http_request(port, "GET", Some(&plugin_host), "/assets/", &[]).await?;
    assert_eq!(response.status, 404);
    let response = http_request(port, "GET", Some(&plugin_host), "/assets", &[]).await?;
    assert_eq!(response.status, 404);
    let response = http_request(port, "GET", Some(&plugin_host), "/../inject.js", &[]).await?;
    assert_eq!(response.status, 404);
    let response = http_request(port, "GET", Some(&plugin_host), "/%2e%2e/inject.js", &[]).await?;
    assert_eq!(response.status, 404);
    let response = http_request(
        port,
        "GET",
        Some(&plugin_host),
        "/__plugin_api/secret.txt",
        &[],
    )
    .await?;
    assert_eq!(response.status, 404);

    // 注入脚本本身
    let response = http_request(
        port,
        "GET",
        Some(&plugin_host),
        "/__plugin_api/inject.js",
        &[],
    )
    .await?;
    assert_eq!(response.status, 200);
    assert!(
        response
            .header("content-type")
            .unwrap_or("")
            .contains("javascript")
    );
    assert!(response.body_text()?.contains("__cogxInjected"));

    // 宿主页面：只注入宿主令牌引导数据，不注入插件脚本
    let response = http_request(port, "GET", Some(&host_host), "/index.html", &[]).await?;
    assert_eq!(response.status, 200);
    let host_html = response.body_text()?;
    let host_bootstrap = extract_bootstrap(&host_html)?;
    assert_eq!(host_bootstrap["role"], "host");
    let host_token = host_bootstrap["token"].as_str().unwrap_or("");
    assert_eq!(host_token.len(), 32);
    assert_ne!(host_token, token);
    assert_eq!(
        host_bootstrap["ws_url"],
        format!("ws://cogx.localhost:{port}/__plugin_api/ws")
    );
    assert!(!host_html.contains("/__plugin_api/inject.js"));
    let host_csp = response
        .header("content-security-policy")
        .context("missing host csp")?;
    assert!(host_csp.contains("frame-src http://*.localhost:*"));
    assert!(host_csp.contains("frame-ancestors 'none'"));
    assert_eq!(response.header("cache-control"), Some("no-store"));
    assert_eq!(response.header("referrer-policy"), Some("no-referrer"));

    // 宿主域不允许访问插件注入脚本
    let response = http_request(
        port,
        "GET",
        Some(&host_host),
        "/__plugin_api/inject.js",
        &[],
    )
    .await?;
    assert_eq!(response.status, 404);
    Ok(())
}

// 覆盖：5 个宿主页面统一落在宿主域，按路径与窗口令牌/定位参数校验归属；旧子域一律拒绝。
#[tokio::test]
async fn host_pages_share_host_domain_and_validate_window_tokens() -> anyhow::Result<()> {
    let env = TempEnv::create("host-domains")?;
    let server = env.start().await?;
    let port = server.port;
    let control_host = format!("cogx.localhost:{port}");

    // 旧宿主子域与工作区域域不再接受
    for retired in [
        format!("dialog.cogx.localhost:{port}"),
        format!("w-00.localhost:{port}"),
        format!("dock.w-00.localhost:{port}"),
        format!("p-00.w-00.localhost:{port}"),
    ] {
        let response = http_request(port, "GET", Some(&retired), "/index.html", &[]).await?;
        assert_eq!(response.status, 400, "retired host {retired}");
    }

    // 控制中心页面对应控制中心窗口令牌
    let control_token = server.state.core.call_blocking(|core| {
        core.ensure_host_window_token(
            "control",
            cogx_core::identity::WindowKind::Control,
            None,
            None,
        )
    })??;
    let response = http_request(port, "GET", Some(&control_host), "/index.html", &[]).await?;
    assert_eq!(response.status, 200);
    let control_html = response.body_text()?;
    let control_base = control_html
        .find("name=\"cogx-base\"")
        .context("host base style missing")?;
    let control_bootstrap = control_html
        .find("cogx-bootstrap")
        .context("host bootstrap missing")?;
    assert!(control_base < control_bootstrap);
    let host_base = http_request(port, "GET", Some(&control_host), "/__cogx_base.css", &[]).await?;
    assert_eq!(host_base.status, 200);
    assert_eq!(
        host_base.header("content-type"),
        Some("text/css; charset=utf-8")
    );
    assert!(host_base.body_text()?.contains("--background:#ffffff"));
    let bootstrap = extract_bootstrap(&control_html)?;
    assert_eq!(bootstrap["role"], "host");
    assert_eq!(bootstrap["token"], control_token.as_str());

    // 工作区主窗：缺少 workspace 参数或令牌不匹配都拒绝
    let response = http_request(port, "GET", Some(&control_host), "/workspace.html", &[]).await?;
    assert_eq!(response.status, 403);
    let workspace_id = cogx_core::contract::WorkspaceId::parse("w-00")?;
    let response = http_request(
        port,
        "GET",
        Some(&control_host),
        "/workspace.html?workspace=w-00",
        &[],
    )
    .await?;
    assert_eq!(response.status, 403);
    let token_workspace = workspace_id.clone();
    let workspace_token = server.state.core.call_blocking(move |core| {
        core.ensure_host_window_token(
            "workspace-w-00",
            cogx_core::identity::WindowKind::Workspace,
            Some(token_workspace),
            None,
        )
    })??;
    let response = http_request(
        port,
        "GET",
        Some(&control_host),
        "/workspace.html?workspace=w-00",
        &[],
    )
    .await?;
    assert_eq!(response.status, 200);
    let bootstrap = extract_bootstrap(&response.body_text()?)?;
    assert_eq!(bootstrap["token"], workspace_token.as_str());

    // 场景预设窗：令牌必须是该预设的独立窗口能力令牌
    let response = http_request(
        port,
        "GET",
        Some(&control_host),
        "/presets.html?workspace=w-00&preset=p-00",
        &[],
    )
    .await?;
    assert_eq!(response.status, 403);
    let preset_id = cogx_core::contract::PresetId::parse("p-00")?;
    let token_workspace = workspace_id.clone();
    let token_preset = preset_id.clone();
    let preset_token = server.state.core.call_blocking(move |core| {
        core.ensure_preset_window_token(&token_workspace, &token_preset)
    })??;
    let response = http_request(
        port,
        "GET",
        Some(&control_host),
        "/presets.html?workspace=w-00&preset=p-00",
        &[],
    )
    .await?;
    assert_eq!(response.status, 200);
    let bootstrap = extract_bootstrap(&response.body_text()?)?;
    assert_eq!(bootstrap["token"], preset_token.as_str());

    // 独立 Dock 页：令牌必须是程序坞窗口能力令牌
    let response = http_request(
        port,
        "GET",
        Some(&control_host),
        "/dock.html?workspace=w-00",
        &[],
    )
    .await?;
    assert_eq!(response.status, 403);
    let token_workspace = workspace_id.clone();
    let dock_token = server
        .state
        .core
        .call_blocking(move |core| core.ensure_dock_window_token(&token_workspace))??;
    let response = http_request(
        port,
        "GET",
        Some(&control_host),
        "/dock.html?workspace=w-00",
        &[],
    )
    .await?;
    assert_eq!(response.status, 200);
    let bootstrap = extract_bootstrap(&response.body_text()?)?;
    assert_eq!(bootstrap["token"], dock_token.as_str());

    // dialog 页必须带 window_label 且令牌身份必须是通知/确认/故障/授权浮窗
    let response = http_request(port, "GET", Some(&control_host), "/dialog.html", &[]).await?;
    assert_eq!(response.status, 403);
    let response = http_request(
        port,
        "GET",
        Some(&control_host),
        "/dialog.html?type=notify&window_label=workspace-w-00",
        &[],
    )
    .await?;
    assert_eq!(response.status, 403);
    let notify_token = server.state.core.call_blocking(|core| {
        core.ensure_host_window_token(
            "notify-n-1",
            cogx_core::identity::WindowKind::DialogNotify,
            None,
            Some("n-1".to_string()),
        )
    })??;
    let response = http_request(
        port,
        "GET",
        Some(&control_host),
        "/dialog.html?type=notify&window_label=notify-n-1",
        &[],
    )
    .await?;
    assert_eq!(response.status, 200);
    let bootstrap = extract_bootstrap(&response.body_text()?)?;
    assert_eq!(bootstrap["token"], notify_token.as_str());
    Ok(())
}

// 覆盖：没有 head/body 的 HTML 片段先补全完整结构，再在 head 最前注入基础样式与引导数据。
#[tokio::test]
async fn html_without_head_or_body_still_gets_injected() -> anyhow::Result<()> {
    let env = TempEnv::create("fragment")?;
    env.add_plugin("fragment", "<div>hi</div>")?;
    let server = env.start().await?;
    let host = format!("fragment.local.w-00.localhost:{}", server.port);
    let response = http_request(server.port, "GET", Some(&host), "/", &[]).await?;
    assert_eq!(response.status, 200);
    let html = response.body_text()?;
    assert!(html.starts_with("<!DOCTYPE html><html><head>"));
    let base_link = html
        .find("name=\"cogx-base\"")
        .context("base style missing")?;
    let bootstrap_index = html.find("cogx-bootstrap").context("bootstrap missing")?;
    let head_end = html.find("</head>").context("head end missing")?;
    let body_open = html.find("<body>").context("body open missing")?;
    let content_index = html.find("<div>hi</div>").context("content missing")?;
    assert!(base_link < bootstrap_index);
    assert!(bootstrap_index < head_end);
    assert!(head_end < body_open);
    assert!(body_open < content_index);
    assert!(html.contains("/__plugin_api/inject.js"));
    assert!(html.ends_with("</body></html>"));
    Ok(())
}

// 覆盖：插件目录里出现 __plugin_api 保留项时整目录拒绝访问。
#[tokio::test]
async fn plugin_directory_with_reserved_entry_is_rejected() -> anyhow::Result<()> {
    let env = TempEnv::create("reserved")?;
    let bad_dir = env.add_plugin("bad", PLUGIN_INDEX)?;
    fs::create_dir_all(bad_dir.join("__plugin_api"))?;
    fs::write(bad_dir.join("__plugin_api").join("secret.txt"), "secret")?;
    let server = env.start().await?;
    let host = format!("bad.local.w-00.localhost:{}", server.port);
    let response = http_request(server.port, "GET", Some(&host), "/", &[]).await?;
    assert_eq!(response.status, 404);
    let response = http_request(
        server.port,
        "GET",
        Some(&host),
        "/__plugin_api/secret.txt",
        &[],
    )
    .await?;
    assert_eq!(response.status, 404);
    Ok(())
}
