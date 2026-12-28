// 状态模块单元测试子模块。

use super::create_state;
use crate::Token;
use crate::contract::AuthRecord;
use crate::contract::PluginConfig;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::identity::SoloWindowRuntime;
use crate::lock_recover;
use crate::runtime::ports::WindowPort;
use crate::runtime::state::PluginAsset;
use cogx_fs as fs;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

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
    let (sender, _receiver) = tokio::sync::mpsc::channel(64);
    {
        state
            .connections
            .insert_connection_for_test(connection, sender);
    }
    {
        let mut tokens = lock_recover(&state.tokens);
        assert!(tokens.add_connection(&domain, connection));
    }
    state.connections.subscribe(
        connection,
        workspace_id.clone(),
        crate::contract::PluginId::from_parts(&crate::contract::SourceId::local(), &plugin_name),
        1,
        1,
        vec![crate::contract::EventName::parse("ping")?],
    )?;
    {
        let mut assets = state.plugin_resources.assets_mut();
        assets.insert(
            domain.clone(),
            PluginAsset {
                directory: root.join("plugin-dir"),
                meta: crate::plugin::meta::parse_index_meta(&plugin_name, b""),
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
        let mut tokens = lock_recover(&state.tokens);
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
        let tokens = lock_recover(&state.tokens);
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
    assert_eq!(state.connections.connection_count(), 0);
    assert_eq!(state.connections.subscription_count(), 0);
    let asset_count = state.plugin_resources.assets().len();
    assert_eq!(asset_count, 0);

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
        let tokens = lock_recover(&state.tokens);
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

// 覆盖：运行中插件读取配置快照优先于磁盘，写盘后同步快照，实例结束后回退磁盘。
#[test]
fn effective_config_prefers_memory_snapshot_then_disk() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-config-snapshot")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(workspace_dir.join(".cogx").join("plugins"))?;
    let record = WorkspaceRecord {
        workspace_id: workspace_id.clone(),
        name: "config".to_string(),
        path: workspace_dir.to_string_lossy().to_string(),
        last_opened_at: None,
        open_on_startup: false,
    };
    let runtime = crate::runtime::workspace::WorkspaceRuntime::load(
        record,
        Arc::clone(&state.mount_sources),
        state.built_in_root.clone(),
    )?;
    {
        let mut workspaces = state.workspace.runtimes_mut();
        workspaces.insert(workspace_id.clone(), runtime);
    }
    let schema = serde_json::json!({
        "workMinutes": { "type": "number", "default": 25 }
    });
    let plugin_id = PluginId::parse("local.alpha")?;
    // 未运行时直接读磁盘配置
    let config_path = workspace_dir
        .join(".cogx")
        .join("config")
        .join("local.alpha.json");
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&config_path, r#"{"workMinutes": 40}"#)?;
    let from_disk = state.effective_plugin_config(&workspace_id, &plugin_id, &schema);
    assert_eq!(from_disk.0.get("workMinutes"), Some(&serde_json::json!(40)));

    // 插件运行后优先读取内存快照
    let registered = state.register_local_instance(
        &workspace_id,
        &PluginName::parse("alpha")?,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
    )?;
    let mut snapshot = PluginConfig::default();
    snapshot
        .0
        .insert("workMinutes".to_string(), serde_json::json!(50));
    assert!(state.update_plugin_config(&workspace_id, &plugin_id, snapshot.clone()));
    assert_eq!(
        state.plugin_config_snapshot(&workspace_id, &plugin_id),
        Some(snapshot)
    );
    let from_memory = state.effective_plugin_config(&workspace_id, &plugin_id, &schema);
    assert_eq!(
        from_memory.0.get("workMinutes"),
        Some(&serde_json::json!(50))
    );

    // 实例结束后快照随令牌销毁，重新回退磁盘
    state.terminate_instance(&registered.domain, None, false, |_| {});
    assert_eq!(
        state.plugin_config_snapshot(&workspace_id, &plugin_id),
        None
    );
    let after = state.effective_plugin_config(&workspace_id, &plugin_id, &schema);
    assert_eq!(after.0.get("workMinutes"), Some(&serde_json::json!(40)));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：授权快照仅在插件运行时存在，更新后立即可读，实例结束后清空。
#[test]
fn auth_snapshot_follows_running_instance() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-auth-snapshot")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.alpha")?;
    assert_eq!(state.plugin_auth_snapshot(&workspace_id, &plugin_id), None);

    let registered = state.register_local_instance(
        &workspace_id,
        &PluginName::parse("alpha")?,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
    )?;
    assert_eq!(
        state.plugin_auth_snapshot(&workspace_id, &plugin_id),
        Some(AuthRecord::default())
    );
    let next = AuthRecord {
        quota_mb: 2048,
        ..AuthRecord::default()
    };
    assert!(state.update_plugin_auth(&workspace_id, &plugin_id, next.clone()));
    assert_eq!(
        state.plugin_auth_snapshot(&workspace_id, &plugin_id),
        Some(next)
    );

    state.terminate_instance(&registered.domain, None, false, |_| {});
    assert_eq!(state.plugin_auth_snapshot(&workspace_id, &plugin_id), None);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 记录 Solo 状态落盘调用的窗口端口替身。
struct PersistRecorder {
    called: Arc<AtomicBool>,
}

impl WindowPort for PersistRecorder {
    fn persist_solo_state(&self, _runtime: &SoloWindowRuntime) {
        self.called.store(true, Ordering::SeqCst);
    }
}

// 覆盖：终止 Solo 实例时先把窗口状态落盘，再吊销令牌。
#[test]
fn terminate_instance_persists_solo_window_before_revoking_token() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-solo-persist")?;
    let mut state = create_state(root.join("logs"))?;
    let called = Arc::new(AtomicBool::new(false));
    state.window_port = Arc::new(PersistRecorder {
        called: Arc::clone(&called),
    });
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("solo-demo")?;
    let registered = state.register_local_instance(
        &workspace_id,
        &plugin_name,
        PluginMode::Solo,
        "solo-w-00-solo-demo".to_string(),
    )?;
    let plugin_id = PluginId::parse("local.solo-demo")?;
    let runtime = SoloWindowRuntime {
        domain: registered.domain.clone(),
        label: "solo-w-00-solo-demo".to_string(),
        workspace_id: workspace_id.clone(),
        plugin_id,
        workspace_root: root.clone(),
        title: "Solo Demo".to_string(),
        is_weblet: false,
        titlebar: true,
        transparent: false,
        devtools_open: false,
        always_on_top: false,
        click_through: false,
        visible: true,
        launch_id: registered.launch_id,
    };
    assert!(state.set_solo_window(&registered.domain, runtime));
    let removed =
        state.terminate_instance(&registered.domain, Some(&registered.token), false, |_| {});
    assert!(removed.is_some());
    assert!(called.load(Ordering::SeqCst));
    let tokens = lock_recover(&state.tokens);
    assert!(tokens.lookup(&registered.token).is_none());
    drop(tokens);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
