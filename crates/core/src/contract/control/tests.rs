use super::GlobalSettings;
use super::RunningPluginView;
use super::StartupMode;
use super::UiLabels;
use super::UiLanguage;
use crate::contract::identifiers::PluginId;
use crate::contract::identifiers::PluginMode;
use crate::contract::instance::InstanceState;
use crate::contract::state::SoloWindowState;

// 覆盖：默认设置恢复上次工作区并开启批量拉起，JSON 往返一致。
#[test]
fn global_settings_defaults_and_round_trips() -> anyhow::Result<()> {
    let settings = GlobalSettings::default();
    assert_eq!(settings.startup_mode, StartupMode::RestoreLastWorkspace);
    assert!(settings.batch_startup_enabled);

    let value = serde_json::to_value(&settings)?;
    assert_eq!(
        value,
        serde_json::json!({
            "startup_mode": "restore_last_workspace",
            "batch_startup_enabled": true,
            "language": null,
            "exit_mode": "keep_in_tray",
            "network_proxy": null,
            "ui": "built-in.origin",
            "theme": "",
            "theme_schedule": { "enabled": false, "rules": [] }
        })
    );
    let parsed: GlobalSettings = serde_json::from_value(value)?;
    assert_eq!(parsed, settings);
    Ok(())
}

// 覆盖：退出偏好使用 snake_case 文本并支持两种取值。
#[test]
fn exit_mode_serializes_snake_case() -> anyhow::Result<()> {
    use super::ExitMode;
    assert_eq!(
        serde_json::to_string(&ExitMode::KeepInTray)?,
        "\"keep_in_tray\""
    );
    assert_eq!(
        serde_json::to_string(&ExitMode::QuitOnLastWindow)?,
        "\"quit_on_last_window\""
    );
    let parsed: ExitMode = serde_json::from_str("\"quit_on_last_window\"")?;
    assert_eq!(parsed, ExitMode::QuitOnLastWindow);
    Ok(())
}

// 覆盖：空对象落默认值，启动模式使用 snake_case 文本。
#[test]
fn global_settings_parse_defaults_and_mode_names() -> anyhow::Result<()> {
    let parsed: GlobalSettings = serde_json::from_str("{}")?;
    assert_eq!(parsed, GlobalSettings::default());
    let mode = serde_json::to_string(&StartupMode::OpenControlCenter)?;
    assert_eq!(mode, "\"open_control_center\"");
    Ok(())
}

// 覆盖：界面语言使用 kebab-case 语言代码，只接受具体语言值。
#[test]
fn ui_language_serializes_concrete_codes() -> anyhow::Result<()> {
    assert_eq!(serde_json::to_string(&UiLanguage::ZhCn)?, "\"zh-cn\"");
    assert_eq!(serde_json::to_string(&UiLanguage::En)?, "\"en\"");
    assert_eq!(UiLanguage::ZhCn.as_str(), "zh-cn");
    let parsed: UiLanguage = serde_json::from_str("\"en\"")?;
    assert_eq!(parsed, UiLanguage::En);
    assert!(serde_json::from_str::<UiLanguage>("\"system\"").is_err());
    Ok(())
}

// 覆盖：原生界面文案默认完整，部分字段反序列化时其余字段保持默认。
#[test]
fn ui_labels_defaults_and_partial_parse() -> anyhow::Result<()> {
    let labels = UiLabels::default();
    assert!(!labels.tray_show_control.is_empty());
    assert_eq!(
        UiLabels::format_template("{title} - closed", "{title}", "Pet"),
        "Pet - closed"
    );
    let parsed: UiLabels = serde_json::from_str(r#"{"tray_quit":"退出"}"#)?;
    assert_eq!(parsed.tray_quit, "退出");
    assert_eq!(parsed.tray_show_control, labels.tray_show_control);
    Ok(())
}

// 覆盖：运行中插件视图包含形态与窗口状态，JSON 字段使用 snake_case。
#[test]
fn running_plugin_view_serializes_window_state() -> anyhow::Result<()> {
    let view = RunningPluginView {
        plugin_id: PluginId::parse("local.demo")?,
        title: "Demo".to_string(),
        mode: PluginMode::Solo,
        is_weblet: false,
        state: InstanceState::Ready,
        started_at: Some(123),
        preset_id: None,
        solo_window: Some(SoloWindowState::default()),
        devtools_open: true,
        memory_bytes: Some(4096),
    };
    let value = serde_json::to_value(&view)?;
    assert_eq!(value["mode"], "solo");
    assert_eq!(value["is_weblet"], false);
    assert_eq!(value["started_at"], 123);
    assert_eq!(value["devtools_open"], true);
    assert_eq!(value["memory_bytes"], 4096);
    assert_eq!(value["solo_window"]["opacity"], 1.0);
    let parsed: RunningPluginView = serde_json::from_value(value)?;
    assert_eq!(parsed, view);
    Ok(())
}
