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

/// 全局设置更新补丁：未提供的字段保持不变。
#[derive(Debug, Clone, Default)]
pub struct SettingsUpdate {
    /// 启动模式。
    pub startup_mode: Option<StartupMode>,
    /// 随启动批量拉起开关。
    pub batch_startup_enabled: Option<bool>,
    /// 退出偏好。
    pub exit_mode: Option<ExitMode>,
    /// 网络代理地址；`Some(None)` 表示清除代理。
    pub network_proxy: Option<Option<String>>,
    /// 开发者模式开关。
    pub developer_mode: Option<bool>,
    /// 控制中心侧栏折叠状态。
    pub control_sidebar_collapsed: Option<bool>,
    /// 工作区主窗侧栏折叠状态。
    pub workspace_sidebar_collapsed: Option<bool>,
    /// 控制中心侧栏宽度（像素）。
    pub control_sidebar_width: Option<u32>,
    /// 工作区主窗侧栏宽度（像素）。
    pub workspace_sidebar_width: Option<u32>,
}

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
    pub fn update(&self, patch: SettingsUpdate) -> anyhow::Result<GlobalSettings> {
        let mut guard = lock_recover(&self.settings);
        let mut next = guard.clone();
        if let Some(mode) = patch.startup_mode {
            next.startup_mode = mode;
        }
        if let Some(enabled) = patch.batch_startup_enabled {
            next.batch_startup_enabled = enabled;
        }
        if let Some(mode) = patch.exit_mode {
            next.exit_mode = mode;
        }
        if let Some(proxy) = patch.network_proxy {
            next.network_proxy = match proxy {
                Some(raw) => Some(normalize_proxy_url(&raw)?),
                None => None,
            };
        }
        if let Some(enabled) = patch.developer_mode {
            next.developer_mode = enabled;
        }
        if let Some(collapsed) = patch.control_sidebar_collapsed {
            next.control_sidebar_collapsed = collapsed;
        }
        if let Some(collapsed) = patch.workspace_sidebar_collapsed {
            next.workspace_sidebar_collapsed = collapsed;
        }
        if let Some(width) = patch.control_sidebar_width {
            next.control_sidebar_width = clamp_sidebar_width(width);
        }
        if let Some(width) = patch.workspace_sidebar_width {
            next.workspace_sidebar_width = clamp_sidebar_width(width);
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
    settings.control_sidebar_width = clamp_sidebar_width(settings.control_sidebar_width);
    settings.workspace_sidebar_width = clamp_sidebar_width(settings.workspace_sidebar_width);
    settings
}

// 侧栏展开宽度允许范围（像素）。
const SIDEBAR_WIDTH_MIN: u32 = 180;
const SIDEBAR_WIDTH_MAX: u32 = 420;

// 把侧栏宽度限制在可拖动范围内。
fn clamp_sidebar_width(width: u32) -> u32 {
    width.clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX)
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
mod tests;
