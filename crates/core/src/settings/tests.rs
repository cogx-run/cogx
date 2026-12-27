// 全局设置存储单元测试：覆盖读写持久化、语言与代理规范化、损坏回退与启动初始化。

use super::GlobalSettingsStore;
use crate::contract::GlobalSettings;
use crate::contract::StartupMode;
use crate::contract::UiLanguage;
use crate::test_support::create_temp_root;
use cogx_fs as fs;

// 覆盖：缺失文件落默认设置且无警告，更新后落盘可被新实例读回。
#[test]
fn loads_defaults_and_persists_updates() -> anyhow::Result<()> {
    let root = create_temp_root("settings-update")?;
    let path = root.join("settings.json");
    let store = GlobalSettingsStore::load(path.clone());
    assert_eq!(store.get(), GlobalSettings::default());
    assert!(store.load_warning().is_none());

    let updated = store.update(super::SettingsUpdate {
        startup_mode: Some(StartupMode::OpenControlCenter),
        batch_startup_enabled: Some(false),
        developer_mode: Some(true),
        control_sidebar_collapsed: Some(true),
        workspace_sidebar_collapsed: Some(true),
        control_sidebar_width: Some(260),
        workspace_sidebar_width: Some(999),
        ..Default::default()
    })?;
    assert_eq!(updated.startup_mode, StartupMode::OpenControlCenter);
    assert!(!updated.batch_startup_enabled);
    assert!(updated.developer_mode);
    assert!(updated.control_sidebar_collapsed);
    assert!(updated.workspace_sidebar_collapsed);
    assert_eq!(updated.control_sidebar_width, 260);
    assert_eq!(updated.workspace_sidebar_width, 420);
    let updated = store.update(super::SettingsUpdate {
        exit_mode: Some(crate::contract::ExitMode::QuitOnLastWindow),
        ..Default::default()
    })?;
    assert_eq!(
        updated.exit_mode,
        crate::contract::ExitMode::QuitOnLastWindow
    );
    assert!(updated.developer_mode);

    let reloaded = GlobalSettingsStore::load(path.clone());
    assert_eq!(reloaded.get(), updated);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：界面语言写入后可被新实例读回，缺省时为空。
#[test]
fn stores_language_and_reloads() -> anyhow::Result<()> {
    let root = create_temp_root("settings-language")?;
    let path = root.join("settings.json");
    let store = GlobalSettingsStore::load(path.clone());
    assert_eq!(store.get().language, None);
    let updated = store.set_language(UiLanguage::En)?;
    assert_eq!(updated.language, Some(UiLanguage::En));
    let reloaded = GlobalSettingsStore::load(path);
    assert_eq!(reloaded.get().language, Some(UiLanguage::En));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：网络代理地址校验与规范化，非法协议/空白与空主机被拒。
#[test]
fn normalizes_and_validates_proxy_url() -> anyhow::Result<()> {
    use super::normalize_proxy_url;
    assert_eq!(
        normalize_proxy_url("  HTTP://127.0.0.1:7890 ")?,
        "http://127.0.0.1:7890"
    );
    assert_eq!(
        normalize_proxy_url("socks5://127.0.0.1:1080")?,
        "socks5://127.0.0.1:1080"
    );
    assert!(normalize_proxy_url("").is_err());
    assert!(normalize_proxy_url("127.0.0.1:7890").is_err());
    assert!(normalize_proxy_url("ftp://127.0.0.1:21").is_err());
    assert!(normalize_proxy_url("http://").is_err());
    assert!(normalize_proxy_url("http://:7890").is_err());
    assert!(normalize_proxy_url("http://host/path").is_err());
    assert!(normalize_proxy_url("http://host 1:80").is_err());
    Ok(())
}

// 覆盖：代理写入后可重新加载读回，传 None 清除代理。
#[test]
fn stores_and_clears_network_proxy() -> anyhow::Result<()> {
    let root = create_temp_root("settings-proxy")?;
    let path = root.join("settings.json");
    let store = GlobalSettingsStore::load(path.clone());
    let updated = store.set_network_proxy(Some("socks5://127.0.0.1:1080".to_string()))?;
    assert_eq!(
        updated.network_proxy.as_deref(),
        Some("socks5://127.0.0.1:1080")
    );
    let reloaded = GlobalSettingsStore::load(path.clone());
    assert_eq!(
        reloaded.get().network_proxy.as_deref(),
        Some("socks5://127.0.0.1:1080")
    );
    let cleared = reloaded.set_network_proxy(None)?;
    assert_eq!(cleared.network_proxy, None);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：损坏文件回退默认设置并给出加载警告。
#[test]
fn corrupted_file_falls_back_to_defaults_with_warning() -> anyhow::Result<()> {
    let root = create_temp_root("settings-corrupted")?;
    let path = root.join("settings.json");
    fs::write(&path, "{broken")?;
    let store = GlobalSettingsStore::load(path);
    assert_eq!(store.get(), GlobalSettings::default());
    assert!(
        store
            .load_warning()
            .unwrap_or_default()
            .contains("corrupted")
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：缺失文件启动初始化按系统 locale 写回完整默认字段，后续启动不覆盖已保存语言。
#[test]
fn load_or_init_writes_complete_defaults_with_system_language() -> anyhow::Result<()> {
    let root = create_temp_root("settings-init-missing")?;
    let path = root.join("settings.json");
    let store = GlobalSettingsStore::load_or_init(path.clone(), UiLanguage::En);
    assert_eq!(store.get().language, Some(UiLanguage::En));
    assert!(store.load_warning().is_none());
    let raw: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(
        raw,
        serde_json::json!({
            "startup_mode": "restore_last_workspace",
            "batch_startup_enabled": true,
            "language": "en",
            "exit_mode": "keep_in_tray",
            "network_proxy": null,
            "ui": "built-in.origin",
            "theme": "",
            "theme_schedule": { "enabled": false, "rules": [] },
            "developer_mode": false,
            "control_sidebar_collapsed": false,
            "workspace_sidebar_collapsed": false,
            "control_sidebar_width": 220,
            "workspace_sidebar_width": 240
        })
    );
    let reloaded = GlobalSettingsStore::load_or_init(path, UiLanguage::ZhCn);
    assert_eq!(reloaded.get().language, Some(UiLanguage::En));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：文件存在但语言/UI/代理为空时补齐默认值并写回完整字段。
#[test]
fn load_or_init_fills_empty_fields_and_persists() -> anyhow::Result<()> {
    let root = create_temp_root("settings-init-empty")?;
    let path = root.join("settings.json");
    fs::write(
        &path,
        "{\"language\": null, \"ui\": \"  \", \"network_proxy\": \"  \"}",
    )?;
    let store = GlobalSettingsStore::load_or_init(path.clone(), UiLanguage::En);
    assert_eq!(store.get().language, Some(UiLanguage::En));
    assert_eq!(store.get().ui, "built-in.origin");
    assert_eq!(store.get().network_proxy, None);
    let raw: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(raw["language"], "en");
    assert_eq!(raw["ui"], "built-in.origin");
    assert_eq!(raw["startup_mode"], "restore_last_workspace");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：已保存语言不被系统默认语言覆盖，损坏文件按默认设置重写并保留警告。
#[test]
fn load_or_init_preserves_saved_language_and_recovers_corrupted_file() -> anyhow::Result<()> {
    let root = create_temp_root("settings-init-saved")?;
    let path = root.join("settings.json");
    fs::write(&path, "{\"language\": \"zh-cn\"}")?;
    let store = GlobalSettingsStore::load_or_init(path.clone(), UiLanguage::En);
    assert_eq!(store.get().language, Some(UiLanguage::ZhCn));
    let raw: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(raw["language"], "zh-cn");
    assert_eq!(raw["ui"], "built-in.origin");

    let corrupted_path = root.join("corrupted.json");
    fs::write(&corrupted_path, "{broken")?;
    let recovered = GlobalSettingsStore::load_or_init(corrupted_path.clone(), UiLanguage::En);
    assert_eq!(recovered.get().language, Some(UiLanguage::En));
    assert!(
        recovered
            .load_warning()
            .unwrap_or_default()
            .contains("corrupted")
    );
    let raw: serde_json::Value = serde_json::from_str(&fs::read_to_string(&corrupted_path)?)?;
    assert_eq!(raw["language"], "en");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：peek_saved_language 只读取合法语言，null、缺失与损坏文件返回 None。
#[test]
fn peek_saved_language_handles_missing_invalid_and_valid_values() -> anyhow::Result<()> {
    use super::peek_saved_language;
    let root = create_temp_root("settings-peek")?;
    let path = root.join("settings.json");
    assert_eq!(peek_saved_language(&path), None);
    fs::write(&path, "{\"language\": null}")?;
    assert_eq!(peek_saved_language(&path), None);
    fs::write(&path, "{broken")?;
    assert_eq!(peek_saved_language(&path), None);
    fs::write(&path, "{\"language\": \"en\"}")?;
    assert_eq!(peek_saved_language(&path), Some(UiLanguage::En));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
