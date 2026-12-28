use super::super::Token;
use super::super::TokenIdentity;
use super::super::WindowKind;
use super::parse_token;
use super::plugin_identity;
use crate::contract::InstanceState;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;

// 覆盖：生成令牌固定为 32 位小写十六进制且可被 parse 还原。
#[test]
fn token_generates_32_lowercase_hex_chars() -> anyhow::Result<()> {
    let token = Token::generate()?;
    let value = token.as_str();
    assert_eq!(value.len(), 32);
    for byte in value.bytes() {
        assert!(byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    }
    assert_eq!(Token::parse(value)?, token);
    Ok(())
}

// 覆盖：长度不符或含大写/非十六进制字符的令牌一律拒绝。
#[test]
fn token_rejects_malformed_values() {
    assert!(Token::parse("").is_err());
    assert!(Token::parse("abc").is_err());
    assert!(Token::parse(&"0".repeat(31)).is_err());
    assert!(Token::parse(&"0".repeat(33)).is_err());
    assert!(Token::parse(&"G".repeat(32)).is_err());
    assert!(Token::parse(&"A".repeat(32)).is_err());
}

// 覆盖：Debug 输出固定脱敏，不泄露令牌原文。
#[test]
fn token_debug_redacts_secret() -> anyhow::Result<()> {
    let token = parse_token("0123456789abcdef0123456789abcdef")?;
    let debug = format!("{token:?}");
    assert_eq!(debug, "Token(***)");
    assert!(!debug.contains("0123456789"));
    Ok(())
}

// 覆盖：插件令牌条目从 loading 起步，mark_ready 后转 ready 且重复调用幂等。
#[test]
fn plugin_token_entry_starts_loading_and_becomes_ready() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("my-tool")?;
    let mut entry = plugin_identity(
        workspace_id,
        plugin_name,
        PluginMode::Dock,
        "workspace-w-00",
    )?;

    assert_eq!(entry.plugin_id(), Some(PluginId::parse("local.my-tool")?));
    assert_eq!(entry.source().map(SourceId::as_str), Some("local"));
    assert_eq!(entry.plugin_name().map(PluginName::as_str), Some("my-tool"));
    assert_eq!(entry.state(), Some(InstanceState::Loading));
    assert_eq!(entry.started_at(), Some(1765584000123));
    assert!(entry.page_connections().is_empty());
    assert!(!entry.page_ready_recorded());
    assert!(entry.auth().is_some());

    entry.mark_ready()?;
    assert_eq!(entry.state(), Some(InstanceState::Ready));
    // 重复握手保持 ready
    entry.mark_ready()?;
    assert_eq!(entry.state(), Some(InstanceState::Ready));
    Ok(())
}

// 覆盖：WindowKind 文本标识覆盖全部窗口类型，宿主窗口判定排除插件承载窗口。
#[test]
fn window_kind_labels_and_host_classification() {
    assert_eq!(WindowKind::Control.as_str(), "control");
    assert_eq!(WindowKind::Workspace.as_str(), "workspace");
    assert_eq!(WindowKind::Presets.as_str(), "presets");
    assert_eq!(WindowKind::Solo.as_str(), "solo");
    assert_eq!(WindowKind::DockPlugin.as_str(), "dock-plugin");
    assert_eq!(WindowKind::Wallpaper.as_str(), "wallpaper");
    assert_eq!(WindowKind::DialogNotify.as_str(), "dialog-notify");
    assert_eq!(WindowKind::DialogConfirm.as_str(), "dialog-confirm");
    assert_eq!(WindowKind::DialogFault.as_str(), "dialog-fault");
    assert!(WindowKind::Control.is_host_window());
    assert!(WindowKind::Workspace.is_host_window());
    assert!(WindowKind::Presets.is_host_window());
    assert!(WindowKind::DialogNotify.is_host_window());
    assert!(WindowKind::DialogConfirm.is_host_window());
    assert!(WindowKind::DialogFault.is_host_window());
    assert!(!WindowKind::Solo.is_host_window());
    assert!(!WindowKind::DockPlugin.is_host_window());
    assert!(!WindowKind::Wallpaper.is_host_window());
}

// 覆盖：壁纸镜像身份使用独立镜像域并按 Solo 形态运行，携带显示器短 ID。
#[test]
fn wallpaper_identity_uses_mirror_domain_and_display_id() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let identity = TokenIdentity::wallpaper(
        workspace_id.clone(),
        SourceId::local(),
        PluginName::parse("clock")?,
        "display1-1920x1080".to_string(),
        "wallpaper-display1-1920x1080".to_string(),
        1765584000123,
        crate::contract::AuthRecord::default(),
    );
    assert!(identity.is_plugin());
    assert!(identity.is_wallpaper());
    assert!(!identity.is_host_window());
    assert_eq!(identity.window_kind(), WindowKind::Wallpaper);
    assert_eq!(identity.plugin_mode(), Some(PluginMode::Solo));
    assert_eq!(identity.wallpaper_display_id(), Some("display1-1920x1080"));
    assert_eq!(
        identity.domain().as_deref(),
        Some("clock.local.w-00.display1-1920x1080.mirror.localhost")
    );
    let normal = plugin_identity(
        workspace_id,
        PluginName::parse("clock")?,
        PluginMode::Solo,
        "solo-w-00-local-clock",
    )?;
    assert!(!normal.is_wallpaper());
    assert_eq!(
        normal.domain().as_deref(),
        Some("clock.local.w-00.localhost")
    );
    Ok(())
}

// 覆盖：通知/确认浮窗身份归属控制中心作用域并携带 subject，工作区窗口身份带 workspace_id。
#[test]
fn token_identity_carries_window_location_and_subject() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let workspace_identity = TokenIdentity::host_window(
        "workspace-w-00".to_string(),
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    );
    assert!(workspace_identity.is_host_window());
    assert_eq!(workspace_identity.workspace_id(), Some(&workspace_id));
    assert_eq!(workspace_identity.window_kind(), WindowKind::Workspace);
    assert_eq!(workspace_identity.subject_id(), None);

    let dialog_identity = TokenIdentity::host_window(
        "confirm-n-2".to_string(),
        WindowKind::DialogConfirm,
        None,
        Some("n-2".to_string()),
    );
    assert!(dialog_identity.is_host_window());
    assert_eq!(dialog_identity.workspace_id(), None);
    assert_eq!(dialog_identity.subject_id(), Some("n-2"));
    Ok(())
}
