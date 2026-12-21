// 状态模块单元测试子模块。

use super::create_state;
use crate::state::PluginAsset;
use cogx_core::Token;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginName;
use cogx_core::contract::WorkspaceId;
use std::fs;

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
        state
            .connections
            .insert_connection_for_test(connection, sender);
    }
    {
        let mut tokens = state
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert!(tokens.add_connection(&domain, connection));
    }
    state.connections.subscribe(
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
    {
        let mut assets = state.plugin_resources.assets_mut();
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
        let mut tokens = state
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        let tokens = state
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        let tokens = state
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
