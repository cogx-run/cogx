//! 全局设置存储：`~/.cogx_global/settings.json` 的读取、默认值回退与原子写回。
//!
//! 缺失或损坏统一按默认设置处理并记录警告；写入先落盘成功再替换内存。
//! 启动入口 `load_or_init` 会把空语言按系统 locale 补齐，并把补齐后的完整字段写回文件。

use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;

use cogx_fs as fs;
use serde_json::Value;

use crate::contract::DEFAULT_UI_ID;
use crate::contract::ExitMode;
use crate::contract::GlobalSettings;
use crate::contract::StartupMode;
use crate::contract::ThemeScheduleConfig;
use crate::contract::UiLanguage;
use crate::error::CogxError;
use crate::file::load_json_or_default;
use crate::file::write_json_atomic;
use crate::lock_recover;

/// 全局设置存储：把设置文件路径与内存镜像收在一处。
#[derive(Debug)]
pub struct GlobalSettingsStore {
    /// `settings.json` 的落盘路径。
    path: PathBuf,
    /// 当前设置的内存镜像。
    settings: Mutex<GlobalSettings>,
    /// 加载阶段发现损坏时的警告文本，供上层记日志。
    load_warning: Option<String>,
}

impl GlobalSettingsStore {
    /// 从磁盘加载全局设置；文件缺失按默认值处理，损坏时回退默认并记录警告。
    pub fn load(path: PathBuf) -> Self {
        let (settings, load_warning) =
            load_json_or_default::<GlobalSettings>(&path, "global settings");
        Self {
            path,
            settings: Mutex::new(settings),
            load_warning,
        }
    }

    /// 启动加载：缺失字段按默认值补齐，空语言用系统 locale 占位，并原子写回完整设置。
    ///
    /// 只有文件缺失、损坏/读取失败或内容需要规范化时才写盘；写盘失败只追加加载警告，不阻断启动。
    pub fn load_or_init(path: PathBuf, default_language: UiLanguage) -> Self {
        let mut warnings: Vec<String> = Vec::new();
        let (settings, should_persist) = match read_settings_value(&path) {
            Ok(Some(raw_value)) => {
                match serde_json::from_value::<GlobalSettings>(raw_value.clone()) {
                    Ok(parsed) => {
                        let normalized = normalize_settings(parsed, default_language);
                        let normalized_value = serde_json::to_value(&normalized).ok();
                        let changed = normalized_value.as_ref() != Some(&raw_value);
                        (normalized, changed)
                    }
                    Err(error) => {
                        warnings.push(format!(
                            "global settings is corrupted {}: {error}",
                            path.display()
                        ));
                        (settings_with_default_language(default_language), true)
                    }
                }
            }
            Ok(None) => (settings_with_default_language(default_language), true),
            Err(error) => {
                warnings.push(error);
                (settings_with_default_language(default_language), true)
            }
        };
        if should_persist && let Err(error) = persist_settings(&path, &settings) {
            warnings.push(format!(
                "failed to write global settings {}: {error}",
                path.display()
            ));
        }
        let load_warning = if warnings.is_empty() {
            None
        } else {
            Some(warnings.join("; "))
        };
        Self {
            path,
            settings: Mutex::new(settings),
            load_warning,
        }
    }

    /// 设置文件在磁盘上的位置。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 加载阶段产生的警告文本，供上层记日志。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 读取当前设置快照。
    pub fn get(&self) -> GlobalSettings {
        let guard = lock_recover(&self.settings);
        guard.clone()
    }

    /// 更新设置：未提供的字段保持不变；原子写盘成功后替换内存镜像。
    pub fn update(
        &self,
        startup_mode: Option<StartupMode>,
        batch_startup_enabled: Option<bool>,
        exit_mode: Option<ExitMode>,
        network_proxy: Option<Option<String>>,
    ) -> anyhow::Result<GlobalSettings> {
        let mut guard = lock_recover(&self.settings);
        let mut next = guard.clone();
        if let Some(mode) = startup_mode {
            next.startup_mode = mode;
        }
        if let Some(enabled) = batch_startup_enabled {
            next.batch_startup_enabled = enabled;
        }
        if let Some(mode) = exit_mode {
            next.exit_mode = mode;
        }
        if let Some(proxy) = network_proxy {
            next.network_proxy = match proxy {
                Some(raw) => Some(normalize_proxy_url(&raw)?),
                None => None,
            };
        }
        if next == *guard {
            return Ok(next);
        }
        self.persist(&next)?;
        *guard = next.clone();
        Ok(next)
    }

    /// 写入界面语言：落盘成功后替换内存镜像并返回最新设置。
    pub fn set_language(&self, language: UiLanguage) -> anyhow::Result<GlobalSettings> {
        let mut guard = lock_recover(&self.settings);
        let mut next = guard.clone();
        next.language = Some(language);
        if next == *guard {
            return Ok(next);
        }
        self.persist(&next)?;
        *guard = next.clone();
        Ok(next)
    }

    /// 设置网络代理；`None` 表示清除代理直连。落盘成功后替换内存镜像。
    pub fn set_network_proxy(&self, proxy: Option<String>) -> anyhow::Result<GlobalSettings> {
        let normalized = match proxy {
            Some(raw) => Some(normalize_proxy_url(&raw)?),
            None => None,
        };
        let mut guard = lock_recover(&self.settings);
        let mut next = guard.clone();
        next.network_proxy = normalized;
        if next == *guard {
            return Ok(next);
        }
        self.persist(&next)?;
        *guard = next.clone();
        Ok(next)
    }

    /// 切换 UI 并同步清空控制中心主题；落盘成功后替换内存镜像。
    pub fn switch_ui(&self, ui: &str) -> anyhow::Result<GlobalSettings> {
        let trimmed = ui.trim();
        if trimmed.is_empty() {
            return Err(CogxError::invalid_argument("ui id must not be empty").into());
        }
        let mut guard = lock_recover(&self.settings);
        let mut next = guard.clone();
        next.ui = trimmed.to_string();
        next.theme = String::new();
        if next == *guard {
            return Ok(next);
        }
        self.persist(&next)?;
        *guard = next.clone();
        Ok(next)
    }

    /// 设置控制中心主题标识；空字符串表示无主题。
    pub fn set_theme(&self, theme: &str) -> anyhow::Result<GlobalSettings> {
        let mut guard = lock_recover(&self.settings);
        let mut next = guard.clone();
        next.theme = theme.trim().to_string();
        if next == *guard {
            return Ok(next);
        }
        self.persist(&next)?;
        *guard = next.clone();
        Ok(next)
    }

    /// 设置控制中心主题时间表；落盘成功后替换内存镜像。
    pub fn set_theme_schedule(
        &self,
        schedule: ThemeScheduleConfig,
    ) -> anyhow::Result<GlobalSettings> {
        let mut guard = lock_recover(&self.settings);
        let mut next = guard.clone();
        next.theme_schedule = schedule;
        if next == *guard {
            return Ok(next);
        }
        self.persist(&next)?;
        *guard = next.clone();
        Ok(next)
    }

    // 原子写回设置文件，目录不存在时先创建。
    fn persist(&self, next: &GlobalSettings) -> anyhow::Result<()> {
        persist_settings(&self.path, next)
    }
}

// 原子写回设置文件，目录不存在时先创建。
fn persist_settings(path: &Path, next: &GlobalSettings) -> anyhow::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(error) = fs::create_dir_all(parent)
    {
        return Err(CogxError::internal(format!(
            "failed to create settings directory {}: {error}",
            parent.display()
        ))
        .into());
    }
    write_json_atomic(path, next)?;
    Ok(())
}

// 读取设置文件并解析成 JSON 对象；缺失返回 None，读盘或解析失败返回警告文本。
fn read_settings_value(path: &Path) -> Result<Option<Value>, String> {
    let raw = match fs::read_to_string(path) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "failed to read global settings {}: {error}",
                path.display()
            ));
        }
    };
    let value: Value = serde_json::from_str(&raw)
        .map_err(|error| format!("global settings is corrupted {}: {error}", path.display()))?;
    if !value.is_object() {
        return Err(format!(
            "global settings is corrupted {}: expected object",
            path.display()
        ));
    }
    Ok(Some(value))
}

// 用默认值构造设置对象，并把语言占位为启动默认语言。
fn settings_with_default_language(default_language: UiLanguage) -> GlobalSettings {
    GlobalSettings {
        language: Some(default_language),
        ..GlobalSettings::default()
    }
}

// 规范化加载后的设置：语言为空时填启动默认语言，空 UI 与空白代理归回默认。
fn normalize_settings(
    mut settings: GlobalSettings,
    default_language: UiLanguage,
) -> GlobalSettings {
    if settings.language.is_none() {
        settings.language = Some(default_language);
    }
    let trimmed_ui = settings.ui.trim();
    if trimmed_ui.is_empty() {
        settings.ui = DEFAULT_UI_ID.to_string();
    } else if trimmed_ui != settings.ui {
        settings.ui = trimmed_ui.to_string();
    }
    if let Some(proxy) = &settings.network_proxy {
        let trimmed = proxy.trim();
        if trimmed.is_empty() {
            settings.network_proxy = None;
        } else if trimmed != proxy {
            settings.network_proxy = Some(trimmed.to_string());
        }
    }
    settings.theme = settings.theme.trim().to_string();
    settings
}

/// 只读取设置文件里已保存的界面语言；缺失、损坏或为空时返回 None。
pub fn peek_saved_language(path: &Path) -> Option<UiLanguage> {
    let raw = fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&raw).ok()?;
    let language = value.get("language")?;
    serde_json::from_value::<UiLanguage>(language.clone()).ok()
}

/// 校验并规范化网络代理地址：只接受 http / https / socks5 / socks5h，且必须含主机名。
pub fn normalize_proxy_url(raw: &str) -> anyhow::Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CogxError::invalid_argument("proxy url must not be empty").into());
    }
    if trimmed.chars().any(|character| character.is_whitespace()) {
        return Err(CogxError::invalid_argument("proxy url must not contain whitespace").into());
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return Err(
            CogxError::invalid_argument("proxy url must include http:// or socks5://").into(),
        );
    };
    let scheme_lower = scheme.to_ascii_lowercase();
    if !matches!(
        scheme_lower.as_str(),
        "http" | "https" | "socks5" | "socks5h"
    ) {
        return Err(
            CogxError::invalid_argument(format!("unsupported proxy scheme: {scheme}")).into(),
        );
    }
    if rest.is_empty()
        || rest.contains('/')
        || rest.contains('?')
        || rest.contains('#')
        || rest.starts_with(':')
    {
        return Err(
            CogxError::invalid_argument("proxy url must be in scheme://host[:port] form").into(),
        );
    }
    Ok(format!("{scheme_lower}://{rest}"))
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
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

        let updated = store.update(
            Some(StartupMode::OpenControlCenter),
            Some(false),
            None,
            None,
        )?;
        assert_eq!(updated.startup_mode, StartupMode::OpenControlCenter);
        assert!(!updated.batch_startup_enabled);
        let updated = store.update(
            None,
            None,
            Some(crate::contract::ExitMode::QuitOnLastWindow),
            None,
        )?;
        assert_eq!(
            updated.exit_mode,
            crate::contract::ExitMode::QuitOnLastWindow
        );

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
                "theme_schedule": { "enabled": false, "rules": [] }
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
}
