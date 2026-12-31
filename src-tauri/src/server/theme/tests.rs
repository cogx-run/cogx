use super::BASE_STYLE_ROUTE;
use super::HOST_BASE_STYLE_ROUTE;
use super::host_base_style_link;
use super::plugin_base_style_link;
use super::push_theme_links;
use crate::test_support::create_temp_root;
use cogx_core::GlobalSettingsStore;
use cogx_core::MountSourceRegistry;
use cogx_core::TokenTable;
use cogx_core::WorkspaceRegistry;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;
use cogx_core::logs::JsonlLogger;
use cogx_core::runtime::ports::FallbackClockPort;
use cogx_core::runtime::ports::NoopEventSink;
use cogx_core::runtime::ports::NoopMetricsPort;
use cogx_core::runtime::ports::NoopWindowPort;
use cogx_core::runtime::state::CoreRuntime;
use cogx_core::runtime::state::CoreRuntimeConfig;
use cogx_core::runtime::state::HostConnection;
use cogx_core::runtime::state::WorkspaceService;
use std::path::PathBuf;
use std::sync::Arc;

// 覆盖：宿主域与插件域基础样式地址固定且互相独立。
#[test]
fn base_style_links_are_stable() {
    assert_eq!(BASE_STYLE_ROUTE, "/__plugin_api/cogx-base.css");
    assert_eq!(HOST_BASE_STYLE_ROUTE, "/__cogx_base.css");
    assert_eq!(
        plugin_base_style_link("demo.local.w-00.localhost"),
        "http://demo.local.w-00.localhost/__plugin_api/cogx-base.css"
    );
    assert_eq!(
        host_base_style_link(4321),
        "http://cogx.localhost:4321/__cogx_base.css"
    );
}

// 组装最小 CoreRuntime，仅用于验证主题链接推送的路由过滤。
fn create_core(log_root: PathBuf) -> anyhow::Result<CoreRuntime> {
    let mut tokens = TokenTable::new();
    tokens.issue(TokenIdentity::control("control".to_string()))?;
    let registry_path = log_root.join("workspaces.json");
    let settings_path = log_root.join("settings.json");
    let mount_sources = Arc::new(MountSourceRegistry::load(log_root.join("sources")));
    let (launchers, _) = cogx_core::launcher::LauncherStore::load(
        log_root.join("launchers.json"),
        log_root.join("cache").join("launchers"),
    );
    Ok(CoreRuntime::new(CoreRuntimeConfig {
        tokens,
        connections: Default::default(),
        state_sync_interval_ms: 0,
        fault_sender: None,
        workspace: WorkspaceService::new(WorkspaceRegistry::load(registry_path)),
        plugin_resources: Default::default(),
        built_in_root: PathBuf::new(),
        logger: JsonlLogger::new(log_root),
        timers: None,
        clock: Arc::new(FallbackClockPort),
        settings: GlobalSettingsStore::load(settings_path),
        startup_show_control: true,
        limits: Default::default(),
        dialogs: Default::default(),
        mount_sources,
        launchers,
        pending_settings_open: None,
        window_port: Arc::new(NoopWindowPort),
        metrics_port: Arc::new(NoopMetricsPort),
        event_sink: Arc::new(NoopEventSink),
    }))
}

// 覆盖：Weblet 文档样式注入完整基础 reset、公开工具类与滚动条规则，变量统一加 --cogx- 前缀。
#[test]
fn weblet_document_css_injects_full_base_with_prefixed_variables() -> anyhow::Result<()> {
    let root = create_temp_root("weblet-document-css")?;
    let core = create_core(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let base = "@layer base{:root{--primary:#171b1f;--foreground:#0f0f10;--cogx-titlebar-height:2.25rem}body{margin:0}::selection{background:var(--primary)}::-webkit-scrollbar-thumb{background-color:color-mix(in srgb,var(--foreground) 28%,transparent)}.cogx-hover:hover{transform:scale(1.03);filter:drop-shadow(0 2px 4px var(--foreground))}.cogx-highlight{outline:2px solid var(--ring)}}";
    let css = super::weblet_document_css(&core, &workspace_id, base);
    assert!(css.contains("--cogx-primary:#171b1f"));
    assert!(css.contains("--cogx-foreground:#0f0f10"));
    assert!(!css.contains("--primary:"));
    assert!(css.contains("@layer base{"));
    assert!(css.contains("body{margin:0}"));
    assert!(css.contains("::selection{background:var(--cogx-primary)}"));
    assert!(css.contains("var(--cogx-foreground)"));
    assert!(css.contains(".cogx-hover:hover{"));
    assert!(css.contains(".cogx-highlight{"));
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：指定窗口推送只发目标连接；不指定时向控制中心与工作区窗口都推送 theme-links。
#[test]
fn push_theme_links_targets_matching_host_connections() -> anyhow::Result<()> {
    let root = create_temp_root("theme-push-links")?;
    let core = create_core(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let connections = core.connections();
    let (control_id, _control_tx, mut control_rx) = connections.register();
    connections.register_host(
        control_id,
        HostConnection {
            connection_id: control_id,
            window_kind: WindowKind::Control,
            window_label: Some(cogx_core::CONTROL_WINDOW_LABEL.to_string()),
            workspace_id: None,
        },
    );
    let (workspace_conn_id, _workspace_tx, mut workspace_rx) = connections.register();
    connections.register_host(
        workspace_conn_id,
        HostConnection {
            connection_id: workspace_conn_id,
            window_kind: WindowKind::Workspace,
            window_label: Some("workspace-w-00".to_string()),
            workspace_id: Some(workspace_id.clone()),
        },
    );
    push_theme_links(
        &core,
        4321,
        Some(&workspace_id),
        Some(cogx_core::CONTROL_WINDOW_LABEL),
    );
    let frame = control_rx.try_recv()?;
    assert!(String::from_utf8_lossy(&frame).contains("theme.links_changed"));
    assert!(workspace_rx.try_recv().is_err());
    push_theme_links(&core, 4321, Some(&workspace_id), None);
    assert!(workspace_rx.try_recv().is_ok());
    assert!(control_rx.try_recv().is_ok());
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}
