// 状态模块单元测试子模块。

use super::create_state;
use cogx_core::GlobalSettingsStore;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginName;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::TokenIdentity;
use std::fs;

// 覆盖：设置界面语言落盘，宿主窗口收到 language-changed，插件页面收到 instance-change。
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
    state
        .connections
        .insert_connection_for_test(plugin_connection, plugin_sender);
    {
        let mut tokens = state
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert!(tokens.add_connection(&registered.domain, plugin_connection));
    }
    let host_identity = TokenIdentity::control("control".to_string());
    let host_connection = state.next_connection_id();
    let (host_sender, mut host_receiver) = tokio::sync::mpsc::unbounded_channel();
    state
        .connections
        .insert_connection_for_test(host_connection, host_sender);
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
    let host_layout = cogx_core::contract::parse_frame_layout(&host_frame)?;
    let host_header: serde_json::Value =
        serde_json::from_slice(&host_frame[host_layout.header_start..host_layout.header_end])?;
    assert_eq!(host_header["event"], "language-changed");
    assert_eq!(host_header["data"]["language"], "en");
    assert_eq!(host_header["sender"], "CogX");

    let plugin_layout = cogx_core::contract::parse_frame_layout(&plugin_frame)?;
    let plugin_header: serde_json::Value = serde_json::from_slice(
        &plugin_frame[plugin_layout.header_start..plugin_layout.header_end],
    )?;
    assert_eq!(plugin_header["event"], "instance-change");
    assert_eq!(plugin_header["sender"], "CogX");
    assert_eq!(
        plugin_header["data"]["changes"],
        serde_json::json!(["language"])
    );
    assert_eq!(plugin_header["data"]["language"], "en");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
