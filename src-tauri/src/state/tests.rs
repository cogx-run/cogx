// 本模块单元测试：覆盖 ServerState 的连接编号、实例登记/结束、宿主窗口令牌与连接清理。

use super::ConnectionHandle;
use super::JsonlLogger;
use super::PluginAsset;
use super::ServerState;
use cogx_core::CogxError;
use cogx_core::GlobalSettingsStore;
use cogx_core::MountSourceRegistry;
use cogx_core::RateLimiter;
use cogx_core::Token;
use cogx_core::TokenTable;
use cogx_core::WorkspaceRegistry;
use cogx_core::bus::EventBus;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginName;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceRecord;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;
use cogx_core::liveness::PageStateTracker;
use futures_util::StreamExt;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;

// 组装最小 ServerState，避免单测启动真实网络与运行时；预签发控制中心窗口令牌。
fn create_state(log_root: PathBuf) -> anyhow::Result<ServerState> {
    let mut token_table = TokenTable::new();
    token_table.issue(TokenIdentity::control("control".to_string()))?;
    let registry_path = log_root.join("workspaces.json");
    let settings_path = registry_path_parent(&log_root);
    let cache_root = log_root.join("cache");
    let mount_sources = Arc::new(MountSourceRegistry::load(log_root.join("sources")));
    Ok(ServerState {
        port: 51234,
        tokens: Mutex::new(token_table),
        ended_tokens: Mutex::new(std::collections::HashSet::new()),
        connections: Mutex::new(HashMap::new()),
        bus: Mutex::new(EventBus::new()),
        page_states: Mutex::new(PageStateTracker::new()),
        state_sync_interval_ms: 0,
        fault_sender: Mutex::new(None),
        plugin_assets: RwLock::new(HashMap::new()),
        workspace_registry: Mutex::new(WorkspaceRegistry::load(registry_path)),
        workspaces: RwLock::new(HashMap::new()),
        host_connections: Mutex::new(HashMap::new()),
        window_requests: Mutex::new(None),
        ready_timeout_secs: 0,
        host_root: PathBuf::new(),
        built_in_root: PathBuf::new(),
        inject_script: String::new(),
        ipc_inject_script: String::new(),
        import_root: PathBuf::new(),
        upload_meta_lock: Mutex::new(()),
        logger: JsonlLogger::new(log_root),
        next_connection_id: AtomicU64::new(0),
        timers: None,
        settings: GlobalSettingsStore::load(settings_path),
        ui_labels: Mutex::new(cogx_core::contract::UiLabels::default()),
        cache_root,
        startup_show_control: AtomicBool::new(true),
        data_cache: RwLock::new(HashMap::new()),
        rate_limiter: Mutex::new(RateLimiter::new()),
        fetch_limits: Mutex::new(super::FetchLimits::default()),
        notifications: Mutex::new(HashMap::new()),
        pending_confirms: Mutex::new(HashMap::new()),
        next_notification_id: AtomicU64::new(0),
        pending_faults: Mutex::new(HashMap::new()),
        memory_baselines: Mutex::new(HashMap::new()),
        plugin_memory: Mutex::new(HashMap::new()),
        mount_sources,
        batch_queues: Mutex::new(HashMap::new()),
        pending_settings_open: Mutex::new(None),
        app_handle: None,
    })
}

// 测试环境用日志根目录拼出设置文件路径，避免写到真实用户目录。
fn registry_path_parent(log_root: &std::path::Path) -> PathBuf {
    log_root.join("settings.json")
}

// 覆盖：页面连接编号从 1 开始单调递增。
#[test]
fn connection_ids_start_at_one_and_increase() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-ids")?;
    let state = create_state(root.clone())?;
    assert_eq!(state.next_connection_id(), PageConnectionId(1));
    assert_eq!(state.next_connection_id(), PageConnectionId(2));
    assert_eq!(state.next_connection_id(), PageConnectionId(3));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：登记本地实例不写启动日志，同域重复登记被拒并回收临时令牌。
#[test]
fn register_local_instance_skips_logging_and_rejects_duplicate() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-register")?;
    let log_root = root.join("logs");
    let state = create_state(log_root.clone())?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("alpha")?;

    let registered = state.register_local_instance(
        &workspace_id,
        &plugin_name,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
    )?;
    assert_eq!(registered.domain, "alpha.local.w-00.localhost");
    assert!(registered.started_at > 0);
    // 同域重复登记被拒绝，且临时令牌被回收
    let duplicate = state.register_local_instance(
        &workspace_id,
        &plugin_name,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
    );
    assert!(duplicate.is_err());
    // 控制中心窗口令牌 + 本次登记的插件令牌
    let token_count = match state.tokens.lock() {
        Ok(table) => table.len(),
        Err(poisoned) => poisoned.into_inner().len(),
    };
    assert_eq!(token_count, 2);
    // token_ready 是纯内存动作，不写启动日志
    assert!(!log_root.join("startup").exists());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：令牌代际/阶段不匹配时不终止；终止时清空运行时状态并最后吊销令牌。
#[test]
fn terminate_instance_cleans_runtime_state_and_revokes_token_last() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-terminate")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("alpha")?;
    let registered = state.register_local_instance(
        &workspace_id,
        &plugin_name,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
    )?;
    let domain = registered.domain.clone();
    let token = registered.token.clone();

    // 挂一条连接与订阅，模拟运行中的页面
    let connection = state.next_connection_id();
    let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
    {
        let mut connections = match state.connections.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        connections.insert(connection, ConnectionHandle { sender });
    }
    {
        let mut tokens = match state.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        assert!(tokens.add_connection(&domain, connection));
    }
    {
        let mut bus = match state.bus.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        bus.subscribe(
            connection,
            workspace_id.clone(),
            cogx_core::contract::PluginId::from_parts(
                &cogx_core::contract::SourceId::local(),
                &plugin_name,
            ),
            1,
            1,
            vec![cogx_core::contract::EventName::parse("ping")?],
        )?;
    }
    {
        let mut assets = match state.plugin_assets.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        assets.insert(
            domain.clone(),
            PluginAsset {
                directory: root.join("plugin-dir"),
                meta: cogx_core::plugin::meta::parse_index_meta(&plugin_name, b""),
            },
        );
    }

    // 令牌不匹配或非 loading 阶段都不能结束实例
    let other_token = Token::parse("ffffffffffffffffffffffffffffffff")?;
    assert!(
        state
            .terminate_instance(&domain, Some(&other_token), true, |_| {})
            .is_none()
    );
    {
        let mut tokens = match state.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.mark_ready(&domain)?;
    }
    assert!(
        state
            .terminate_instance(&domain, Some(&token), true, |_| {})
            .is_none()
    );

    let logged = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let logged_flag = std::sync::Arc::clone(&logged);
    let removed = state.terminate_instance(&domain, Some(&token), false, |instance| {
        assert_eq!(instance.domain().as_deref(), Some(domain.as_str()));
        // 令牌最后清理：日志回调执行时令牌仍然有效
        let tokens = match state.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        assert!(tokens.lookup(&token).is_some());
        logged_flag.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    assert!(removed.is_some());
    assert!(logged.load(std::sync::atomic::Ordering::SeqCst));
    // 插件令牌被吊销，控制中心窗口令牌仍保留
    let token_count = match state.tokens.lock() {
        Ok(table) => table.len(),
        Err(poisoned) => poisoned.into_inner().len(),
    };
    assert_eq!(token_count, 1);
    let connection_count = match state.connections.lock() {
        Ok(table) => table.len(),
        Err(poisoned) => poisoned.into_inner().len(),
    };
    assert_eq!(connection_count, 0);
    let subscription_count = match state.bus.lock() {
        Ok(bus) => bus.subscription_count(),
        Err(poisoned) => poisoned.into_inner().subscription_count(),
    };
    assert_eq!(subscription_count, 0);
    let asset_count = match state.plugin_assets.read() {
        Ok(assets) => assets.len(),
        Err(poisoned) => poisoned.into_inner().len(),
    };
    assert_eq!(asset_count, 0);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：宿主窗口令牌按标签幂等签发、可查身份与工作区存活状态，吊销后令牌失效。
#[test]
fn host_window_tokens_issue_revoke_and_track_workspace_windows() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-host-windows")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let first = state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    )?;
    let second = state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    )?;
    assert_eq!(first, second);
    assert!(state.has_live_workspace_windows(&workspace_id));
    let identity = state.host_window_identity("workspace-w-00");
    assert!(identity.is_some());
    if let Some((token, identity)) = identity {
        assert_eq!(token, first);
        assert_eq!(identity.window_kind, Some(WindowKind::Workspace));
        assert_eq!(identity.workspace_id, Some(workspace_id.clone()));
    }
    assert!(state.revoke_host_window("workspace-w-00").is_some());
    assert!(state.host_window_token("workspace-w-00").is_none());
    assert!(state.authenticate(first.as_str()).is_none());
    assert!(!state.has_live_workspace_windows(&workspace_id));
    // 控制中心令牌不受工作区窗口吊销影响
    assert!(state.host_window_token("control").is_some());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：同标签重签且身份不一致时吊销旧令牌并清理旧连接，避免遗留无主令牌。
#[test]
fn host_window_token_reissue_revokes_stale_token_and_connections() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-host-reissue")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let first = state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id),
        None,
    )?;
    // 模拟旧窗口仍挂着一条宿主连接
    let connection = state.next_connection_id();
    let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
    {
        let mut connections = match state.connections.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        connections.insert(connection, ConnectionHandle { sender });
    }
    let identity = state.host_window_identity("workspace-w-00");
    assert!(identity.is_some());
    if let Some((_, identity)) = identity {
        state.register_host_connection(connection, &identity);
    }
    // 同标签换成 dialog 身份：旧令牌失效、旧连接被清理、新令牌生效
    let second = state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::DialogNotify,
        None,
        Some("n-1".to_string()),
    )?;
    assert_ne!(first, second);
    assert!(state.authenticate(first.as_str()).is_none());
    assert!(state.authenticate(second.as_str()).is_some());
    let host_connection_count = match state.host_connections.lock() {
        Ok(guard) => guard.len(),
        Err(poisoned) => poisoned.into_inner().len(),
    };
    assert_eq!(host_connection_count, 0);
    let connection_count = match state.connections.lock() {
        Ok(guard) => guard.len(),
        Err(poisoned) => poisoned.into_inner().len(),
    };
    assert_eq!(connection_count, 0);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：按窗口终止实例只结束该窗口的 Dock 实例，不影响同工作区的 Solo 实例。
#[test]
fn terminate_instances_in_window_only_targets_matching_window() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-terminate-window")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let dock = state.register_local_instance(
        &workspace_id,
        &PluginName::parse("dock-demo")?,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
    )?;
    let solo = state.register_local_instance(
        &workspace_id,
        &PluginName::parse("solo-demo")?,
        PluginMode::Solo,
        "solo-w-00-solo-demo".to_string(),
    )?;
    assert!(state.has_running_instances(&workspace_id));
    let terminated = state.terminate_instances_in_window(&workspace_id, "workspace-w-00");
    assert_eq!(terminated, 1);
    {
        let tokens = match state.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        assert!(tokens.lookup_by_domain(&dock.domain).is_none());
        assert!(tokens.lookup_by_domain(&solo.domain).is_some());
    }
    assert!(state.has_running_instances(&workspace_id));
    let remaining = state.terminate_instances_in_window(&workspace_id, "solo-w-00-solo-demo");
    assert_eq!(remaining, 1);
    assert!(!state.has_running_instances(&workspace_id));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：出网 fetch 并发闸门限制单实例并发并允许释放后继续获取。
#[tokio::test]
async fn fetch_gate_limits_plugin_concurrency_and_releases_permits() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-fetch-gate")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = cogx_core::contract::PluginId::parse("local.net")?;
    let mut permits = Vec::new();
    for _ in 0..8 {
        permits.push(
            state
                .acquire_fetch_permit(&workspace_id, &plugin_id)
                .await?,
        );
    }
    // 第 9 个请求进入排队，超时说明被单实例并发上限挡住
    let blocked = tokio::time::timeout(
        std::time::Duration::from_millis(30),
        state.acquire_fetch_permit(&workspace_id, &plugin_id),
    )
    .await;
    assert!(blocked.is_err());
    // 释放一个名额后排队请求可以获得许可
    permits.pop();
    let next = tokio::time::timeout(
        std::time::Duration::from_millis(200),
        state.acquire_fetch_permit(&workspace_id, &plugin_id),
    )
    .await??;
    drop(next);
    drop(permits);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：单实例排队超过 32 时立即返回 RATE_LIMITED，不无限堆积。
#[tokio::test]
async fn fetch_gate_rejects_queue_beyond_limit() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-fetch-queue")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = cogx_core::contract::PluginId::parse("local.net")?;
    let mut permits = Vec::new();
    for _ in 0..8 {
        permits.push(
            state
                .acquire_fetch_permit(&workspace_id, &plugin_id)
                .await?,
        );
    }
    // 先让 32 个排队请求全部进入信号量等待队列
    let mut waiters = futures_util::stream::FuturesUnordered::new();
    for _ in 0..32 {
        waiters.push(state.acquire_fetch_permit(&workspace_id, &plugin_id));
    }
    let mut next_waiter = Box::pin(waiters.next());
    tokio::select! {
        _ = tokio::time::sleep(std::time::Duration::from_millis(20)) => {}
        _ = &mut next_waiter => {
            return Err(anyhow::anyhow!("queued fetch permit should stay blocked"));
        }
    }
    let rejected = state.acquire_fetch_permit(&workspace_id, &plugin_id).await;
    match rejected {
        Ok(_) => return Err(anyhow::anyhow!("33rd queued fetch should be rejected")),
        Err(error) => {
            let cogx = match error.downcast::<CogxError>() {
                Ok(value) => value,
                Err(_) => return Err(anyhow::anyhow!("expected CogxError")),
            };
            assert_eq!(cogx.code, ErrorCode::RateLimited);
            assert!(cogx.message.contains("fetch queue is full"));
        }
    }
    drop(permits);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：全局并发达到 64 后，新插件请求返回 RATE_LIMITED。
#[tokio::test]
async fn fetch_gate_rejects_requests_beyond_global_limit() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-fetch-global")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let mut permits = Vec::new();
    for plugin_index in 0..8 {
        let plugin_id = cogx_core::contract::PluginId::parse(&format!("local.net-{plugin_index}"))?;
        for _ in 0..8 {
            permits.push(
                state
                    .acquire_fetch_permit(&workspace_id, &plugin_id)
                    .await?,
            );
        }
    }
    let ninth = cogx_core::contract::PluginId::parse("local.net-8")?;
    let rejected = state.acquire_fetch_permit(&workspace_id, &ninth).await;
    match rejected {
        Ok(_) => {
            return Err(anyhow::anyhow!(
                "request beyond global fetch limit should be rejected"
            ));
        }
        Err(error) => {
            let cogx = match error.downcast::<CogxError>() {
                Ok(value) => value,
                Err(_) => return Err(anyhow::anyhow!("expected CogxError")),
            };
            assert_eq!(cogx.code, ErrorCode::RateLimited);
            assert!(cogx.message.contains("global"));
        }
    }
    drop(permits);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：实例结束移除闸门记录后，同名插件可重新获得完整并发名额。
#[tokio::test]
async fn fetch_gate_release_removes_plugin_record() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-fetch-release")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = cogx_core::contract::PluginId::parse("local.net")?;
    let mut old_permits = Vec::new();
    for _ in 0..8 {
        old_permits.push(
            state
                .acquire_fetch_permit(&workspace_id, &plugin_id)
                .await?,
        );
    }
    state.release_fetch_limit(&workspace_id, &plugin_id);
    let fresh = tokio::time::timeout(std::time::Duration::from_millis(200), async {
        let mut permits = Vec::new();
        for _ in 0..8 {
            permits.push(
                state
                    .acquire_fetch_permit(&workspace_id, &plugin_id)
                    .await?,
            );
        }
        Ok::<_, anyhow::Error>(permits)
    })
    .await??;
    drop(fresh);
    drop(old_permits);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：工作区空闲判断综合存活窗口令牌与运行实例，任一存在都不算空闲。
#[test]
fn workspace_is_idle_requires_no_runtime_instances_or_windows() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-workspace-idle")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(workspace_dir.join(".cogx").join("plugins"))?;
    let record = WorkspaceRecord {
        workspace_id: workspace_id.clone(),
        name: "idle".to_string(),
        path: workspace_dir.to_string_lossy().to_string(),
        last_opened_at: None,
        open_on_startup: false,
    };
    let runtime = crate::workspace::WorkspaceRuntime::load(
        record,
        Arc::clone(&state.mount_sources),
        state.built_in_root.clone(),
    )?;
    {
        let mut workspaces = match state.workspaces.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        workspaces.insert(workspace_id.clone(), runtime);
    }
    assert!(state.workspace_is_idle(&workspace_id));
    let _window_token = state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    )?;
    assert!(!state.workspace_is_idle(&workspace_id));
    assert!(state.revoke_host_window("workspace-w-00").is_some());
    assert!(state.workspace_is_idle(&workspace_id));
    let registered = state.register_local_instance(
        &workspace_id,
        &PluginName::parse("idle-demo")?,
        PluginMode::Solo,
        "solo-w-00-idle-demo".to_string(),
    )?;
    assert!(!state.workspace_is_idle(&workspace_id));
    state.terminate_instance(&registered.domain, None, false, |_| {});
    assert!(state.workspace_is_idle(&workspace_id));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：故障挂起记录支持去重判断、取出、放回与清理。
#[test]
fn manages_pending_faults() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-faults")?;
    let state = create_state(root.join("logs"))?;
    let fault = cogx_core::contract::PluginFault {
        kind: cogx_core::contract::PluginFaultKind::ReadyTimeout,
        workspace_id: WorkspaceId::parse("w-00")?,
        plugin_id: cogx_core::contract::PluginId::parse("local.pet")?,
        domain: "pet.local.w-00.localhost".to_string(),
        message: "ready handshake timed out".to_string(),
    };
    assert!(!state.has_pending_fault(&fault));
    state.remember_fault("n-1".to_string(), fault.clone());
    assert!(state.has_pending_fault(&fault));
    assert_eq!(state.take_fault("n-1"), Some(fault.clone()));
    assert!(!state.has_pending_fault(&fault));
    state.restore_fault("n-1".to_string(), fault.clone());
    state.forget_fault("n-1");
    assert!(!state.has_pending_fault(&fault));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：插件内存估算按插件域读写，清理后快照不再包含该实例。
#[test]
fn stores_and_clears_plugin_memory() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-memory")?;
    let state = create_state(root.join("logs"))?;
    let domain = "demo.local.w-00.localhost".to_string();
    {
        let mut memory = match state.plugin_memory.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        memory.insert(domain.clone(), 4096);
    }
    assert_eq!(state.plugin_memory_bytes(&domain), Some(4096));
    assert_eq!(state.plugin_memory_snapshot().len(), 1);
    state.clear_plugin_memory(&domain);
    assert_eq!(state.plugin_memory_bytes(&domain), None);
    assert!(state.plugin_memory_snapshot().is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：设置界面语言落盘并分别向宿主连接与插件页面连接广播 language-changed。
#[test]
fn set_language_persists_and_broadcasts_to_host_and_plugins() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-language")?;
    let log_root = root.join("logs");
    let state = create_state(log_root.clone())?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("alpha")?;
    let registered = state.register_local_instance(
        &workspace_id,
        &plugin_name,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
    )?;
    let plugin_connection = state.next_connection_id();
    let (plugin_sender, mut plugin_receiver) = tokio::sync::mpsc::unbounded_channel();
    {
        let mut connections = match state.connections.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        connections.insert(
            plugin_connection,
            ConnectionHandle {
                sender: plugin_sender,
            },
        );
    }
    {
        let mut tokens = match state.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        assert!(tokens.add_connection(&registered.domain, plugin_connection));
    }
    let host_identity = TokenIdentity::control("control".to_string());
    let host_connection = state.next_connection_id();
    let (host_sender, mut host_receiver) = tokio::sync::mpsc::unbounded_channel();
    {
        let mut connections = match state.connections.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        connections.insert(
            host_connection,
            ConnectionHandle {
                sender: host_sender,
            },
        );
    }
    state.register_host_connection(host_connection, &host_identity);

    assert_eq!(state.current_language(), None);
    state.set_language(cogx_core::contract::UiLanguage::En)?;
    assert_eq!(
        state.current_language(),
        Some(cogx_core::contract::UiLanguage::En)
    );
    let reloaded = GlobalSettingsStore::load(log_root.join("settings.json"));
    assert_eq!(
        reloaded.get().language,
        Some(cogx_core::contract::UiLanguage::En)
    );

    let host_frame = host_receiver
        .try_recv()
        .map_err(|error| anyhow::anyhow!("host frame missing: {error}"))?;
    let plugin_frame = plugin_receiver
        .try_recv()
        .map_err(|error| anyhow::anyhow!("plugin frame missing: {error}"))?;
    for frame in [host_frame, plugin_frame] {
        let layout = cogx_core::contract::parse_frame_layout(&frame)?;
        let header: serde_json::Value =
            serde_json::from_slice(&frame[layout.header_start..layout.header_end])?;
        assert_eq!(header["event"], "language-changed");
        assert_eq!(header["data"]["language"], "en");
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
