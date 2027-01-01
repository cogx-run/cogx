//! 快捷键：组合键归一化与校验、可绑定事件静态目录、绑定存储 `~/.cogx_global/shortcuts.json`。
//!
//! 只存用户当前绑定；读取缺失或损坏时回退默认值（全局为空、应用内为工作区主窗预置行）；
//! 更新先校验整组再原子写盘，写盘成功后才替换内存镜像。

use std::collections::HashSet;
use std::fmt;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::contract::ErrorCode;
use crate::contract::SHORTCUT_ACTION_CONTROL_OPEN;
use crate::contract::SHORTCUT_ACTION_WORKSHOP_OPEN;
use crate::contract::SHORTCUT_PLUGIN_EVENT_PREFIX;
use crate::contract::ShortcutBinding;
use crate::contract::ShortcutEventView;
use crate::contract::ShortcutScope;
use crate::error::CogxError;
use crate::file::load_json_or_default;
use crate::file::write_json_atomic;

/// 一条绑定行最多同时触发的事件数。
pub const MAX_EVENTS_PER_BINDING: usize = 8;
/// 每一组最多绑定的行数。
pub const MAX_BINDINGS_PER_SCOPE: usize = 64;
/// 组合键文本最大长度。
pub const MAX_ACCELERATOR_LEN: usize = 48;

/// 快捷键平台语义：非 macOS 上 `Mod` 与 `Ctrl` 指向同一个物理修饰键（Control）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutPlatform {
    /// macOS：`Mod` 为 Command，`Ctrl` 为 Control，两者是不同按键。
    MacOs,
    /// 其它平台：`Mod` 与 `Ctrl` 都映射为 Control。
    Other,
}

impl ShortcutPlatform {
    /// 当前运行平台，由编译目标决定；与前端 `isMacPlatform()` 的判定保持一致。
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Other
        }
    }
}

/// 系统保留组合（macOS，归一化形式）：保存时直接拒绝。
const RESERVED_ACCELERATORS_MACOS: [&str; 6] = [
    "Mod+Tab",
    "Alt+Tab",
    "Mod+Space",
    "Mod+L",
    "Alt+F4",
    "Ctrl+Alt+Delete",
];

/// 系统保留组合（非 macOS）：`Mod+Tab` 即 Ctrl+Tab，是应用内默认快捷键，不在此列。
const RESERVED_ACCELERATORS_OTHER: [&str; 5] =
    ["Alt+Tab", "Mod+Space", "Mod+L", "Alt+F4", "Ctrl+Alt+Delete"];

// 按平台取保留组合列表。
fn reserved_accelerators(platform: ShortcutPlatform) -> &'static [&'static str] {
    match platform {
        ShortcutPlatform::MacOs => &RESERVED_ACCELERATORS_MACOS,
        ShortcutPlatform::Other => &RESERVED_ACCELERATORS_OTHER,
    }
}

// 平台等价键：非 macOS 把 Ctrl 折算成 Mod，使同键组合在重复与保留判定中一致；
// 同一组合键在非 macOS 同时写 Mod 与 Ctrl 视为非法（同一物理键重复出现）。
fn platform_equivalent_key(
    normalized: &str,
    platform: ShortcutPlatform,
) -> Result<String, ShortcutError> {
    if platform == ShortcutPlatform::MacOs {
        return Ok(normalized.to_string());
    }
    let parts: Vec<&str> = normalized.split('+').collect();
    let Some((key, modifiers)) = parts.split_last() else {
        return Err(ShortcutError::Invalid("accelerator is empty".to_string()));
    };
    let has_mod = modifiers.contains(&"Mod");
    let has_ctrl = modifiers.contains(&"Ctrl");
    if has_mod && has_ctrl {
        return Err(ShortcutError::Invalid(
            "Mod and Ctrl are the same modifier on this platform".to_string(),
        ));
    }
    let mut tokens: Vec<String> = Vec::with_capacity(parts.len());
    for modifier in modifiers {
        let mapped = if *modifier == "Ctrl" { "Mod" } else { modifier };
        tokens.push(mapped.to_string());
    }
    tokens.push((*key).to_string());
    Ok(tokens.join("+"))
}

/// 快捷键校验失败原因：`code()` 供界面按错误码查字典，`message()` 保留英文诊断细节给日志。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortcutError {
    /// 组合键文本或事件参数格式不合法。
    Invalid(String),
    /// 缺少必需的修饰键。
    ModifierRequired(String),
    /// 命中系统保留组合。
    Reserved(String),
    /// 同一组内组合键重复。
    Duplicate(String),
    /// 绑定的事件为空、未知或不可用。
    EventInvalid(String),
    /// 绑定行数或每行事件数超过上限。
    LimitExceeded(String),
}

impl ShortcutError {
    /// 对应宿主错误码，前端按 `errors.<CODE>` 字典本地化展示。
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Invalid(_) => ErrorCode::ShortcutInvalid,
            Self::ModifierRequired(_) => ErrorCode::ShortcutModifierRequired,
            Self::Reserved(_) => ErrorCode::ShortcutReserved,
            Self::Duplicate(_) => ErrorCode::ShortcutDuplicate,
            Self::EventInvalid(_) => ErrorCode::ShortcutEventInvalid,
            Self::LimitExceeded(_) => ErrorCode::ShortcutLimitExceeded,
        }
    }

    /// 英文诊断文本，只用于日志与旧调用方兜底。
    pub fn message(&self) -> &str {
        match self {
            Self::Invalid(message)
            | Self::ModifierRequired(message)
            | Self::Reserved(message)
            | Self::Duplicate(message)
            | Self::EventInvalid(message)
            | Self::LimitExceeded(message) => message,
        }
    }

    /// 转成带具体错误码的宿主标准错误。
    pub fn into_cogx_error(self) -> CogxError {
        CogxError::new(self.code(), self.message().to_string())
    }
}

impl fmt::Display for ShortcutError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message())
    }
}

/// 单个可绑定事件声明。
pub struct ShortcutEventSpec {
    /// 事件标识。
    pub id: &'static str,
    /// 所属作用域。
    pub scope: ShortcutScope,
    /// 事件分组：host / workspace。
    pub group: &'static str,
    /// 展示标题（中文兜底文案，前端按 id 查多语言字典）。
    pub title: &'static str,
    /// 一句话描述。
    pub description: &'static str,
    /// 推荐快捷键。
    pub recommended: Option<&'static str>,
}

/// 宿主与工作区主窗的静态可绑定事件目录；插件事件在运行时从插件元数据合并。
pub const SHORTCUT_EVENT_SPECS: &[ShortcutEventSpec] = &[
    ShortcutEventSpec {
        id: SHORTCUT_ACTION_CONTROL_OPEN,
        scope: ShortcutScope::Global,
        group: "host",
        title: "打开控制中心",
        description: "显示并聚焦 CogX 控制中心",
        recommended: Some("Ctrl+Alt+Space"),
    },
    ShortcutEventSpec {
        id: SHORTCUT_ACTION_WORKSHOP_OPEN,
        scope: ShortcutScope::Global,
        group: "host",
        title: "打开 CogX 工坊",
        description: "打开控制中心并定位到 CogX 工坊首页",
        recommended: Some("Ctrl+Alt+W"),
    },
    ShortcutEventSpec {
        id: "workspace.tab.next",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "下一个标签",
        description: "切换到右侧相邻标签页",
        recommended: Some("Ctrl+Tab"),
    },
    ShortcutEventSpec {
        id: "workspace.tab.previous",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "上一个标签",
        description: "切换到左侧相邻标签页",
        recommended: Some("Ctrl+Shift+Tab"),
    },
    ShortcutEventSpec {
        id: "workspace.tab.close",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "关闭当前标签",
        description: "关闭当前激活的工作区标签页",
        recommended: Some("Mod+W"),
    },
    ShortcutEventSpec {
        id: "workspace.sidebar.toggle",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "展开 / 收起侧栏",
        description: "切换工作区主窗左侧栏的展开状态",
        recommended: Some("Mod+B"),
    },
    ShortcutEventSpec {
        id: "workspace.files.focus",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "聚焦文件列表",
        description: "把键盘焦点移到工作区文件列表",
        recommended: Some("Mod+Shift+E"),
    },
    ShortcutEventSpec {
        id: "workspace.search.open",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "打开工作区搜索",
        description: "弹出工作区文件与插件搜索窗",
        recommended: Some("Mod+K"),
    },
];

/// 按静态目录生成可绑定事件视图。
pub fn static_event_views() -> Vec<ShortcutEventView> {
    SHORTCUT_EVENT_SPECS
        .iter()
        .map(|spec| ShortcutEventView {
            id: spec.id.to_string(),
            scope: spec.scope,
            group: spec.group.to_string(),
            title: spec.title.to_string(),
            description: spec.description.to_string(),
            recommended: spec.recommended.map(str::to_string),
            plugin_id: None,
            plugin_name: None,
        })
        .collect()
}

/// 指定作用域的静态事件 id 集合。
pub fn static_event_ids(scope: ShortcutScope) -> HashSet<String> {
    SHORTCUT_EVENT_SPECS
        .iter()
        .filter(|spec| spec.scope == scope)
        .map(|spec| spec.id.to_string())
        .collect()
}

/// 工作区主窗预置的应用内快捷键行。
pub fn default_in_app_bindings() -> Vec<ShortcutBinding> {
    SHORTCUT_EVENT_SPECS
        .iter()
        .filter(|spec| spec.scope == ShortcutScope::InApp)
        .filter_map(|spec| {
            let recommended = spec.recommended?;
            Some(ShortcutBinding {
                accelerator: recommended.to_string(),
                events: vec![spec.id.to_string()],
                enabled: true,
            })
        })
        .collect()
}

/// 构造插件全局事件标识：`plugin:<插件标识>:<快捷键 id>`。
pub fn plugin_event_id(plugin_id: &str, shortcut_id: &str) -> String {
    format!("{SHORTCUT_PLUGIN_EVENT_PREFIX}{plugin_id}:{shortcut_id}")
}

/// 解析插件全局事件标识；仅在带 `plugin:` 前缀且含插件标识与快捷键 id 时返回两部分。
pub fn parse_plugin_event_id(event_id: &str) -> Option<(&str, &str)> {
    let rest = event_id.strip_prefix(SHORTCUT_PLUGIN_EVENT_PREFIX)?;
    let (plugin_id, shortcut_id) = rest.rsplit_once(':')?;
    if plugin_id.is_empty() || shortcut_id.is_empty() {
        return None;
    }
    Some((plugin_id, shortcut_id))
}

// 归一化单个修饰键；未知修饰键返回 None。
fn normalize_modifier(raw: &str) -> Option<&'static str> {
    match raw.to_ascii_lowercase().as_str() {
        "mod" | "cmdorctrl" | "commandorcontrol" | "cmd" | "command" | "meta" | "super" => {
            Some("Mod")
        }
        "ctrl" | "control" => Some("Ctrl"),
        "alt" | "option" => Some("Alt"),
        "shift" => Some("Shift"),
        _ => None,
    }
}

// 归一化主键名；未知键返回 None。
fn normalize_key(raw: &str) -> Option<String> {
    let upper = raw.to_ascii_uppercase();
    if upper.len() == 1 {
        let ch = upper.chars().next()?;
        if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
            return Some(upper);
        }
    }
    if let Some(number) = upper.strip_prefix('F')
        && let Ok(value) = number.parse::<u8>()
        && (1..=24).contains(&value)
        && number.len() <= 2
    {
        return Some(upper);
    }
    let named = match raw.to_ascii_lowercase().as_str() {
        "tab" => "Tab",
        "enter" | "return" => "Enter",
        "space" | "spacebar" => "Space",
        "escape" | "esc" => "Escape",
        "backspace" => "Backspace",
        "delete" | "del" => "Delete",
        "insert" | "ins" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" | "pgup" => "PageUp",
        "pagedown" | "pgdn" => "PageDown",
        "up" | "arrowup" => "Up",
        "down" | "arrowdown" => "Down",
        "left" | "arrowleft" => "Left",
        "right" | "arrowright" => "Right",
        "comma" => "Comma",
        "period" | "dot" => "Period",
        "slash" => "Slash",
        "semicolon" => "Semicolon",
        "quote" => "Quote",
        "bracketleft" => "BracketLeft",
        "bracketright" => "BracketRight",
        "backslash" => "Backslash",
        "minus" => "Minus",
        "equal" => "Equal",
        "backquote" => "Backquote",
        _ => return None,
    };
    Some(named.to_string())
}

// 判断主键是否为功能键（F1-F24）：应用内允许不带修饰键的功能键。
fn is_function_key(key: &str) -> bool {
    matches!(key.as_bytes(), [b'F', ..])
        && key[1..].parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))
}

/// 归一化组合键：修饰键按 `Mod`、`Ctrl`、`Alt`、`Shift` 顺序排列，主键按规范名输出。
///
/// 只做格式归一化，不检查修饰键数量与保留名单；用于解析插件 `default` 等推荐值。
pub fn normalize_accelerator(raw: &str) -> Result<String, ShortcutError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_ACCELERATOR_LEN {
        return Err(ShortcutError::Invalid(
            "accelerator must be 1 to 48 characters".to_string(),
        ));
    }
    let parts: Vec<&str> = trimmed.split('+').map(str::trim).collect();
    if parts.iter().any(|part| part.is_empty()) {
        return Err(ShortcutError::Invalid(
            "accelerator contains an empty part".to_string(),
        ));
    }
    let Some((key_raw, modifier_raws)) = parts.split_last() else {
        return Err(ShortcutError::Invalid("accelerator is empty".to_string()));
    };
    let key = normalize_key(key_raw)
        .ok_or_else(|| ShortcutError::Invalid(format!("unsupported key: {key_raw}")))?;
    let mut has_mod = false;
    let mut has_ctrl = false;
    let mut has_alt = false;
    let mut has_shift = false;
    for raw_modifier in modifier_raws {
        let normalized_modifier = normalize_modifier(raw_modifier).ok_or_else(|| {
            ShortcutError::Invalid(format!("unsupported modifier: {raw_modifier}"))
        })?;
        match normalized_modifier {
            "Mod" if !has_mod => has_mod = true,
            "Ctrl" if !has_ctrl => has_ctrl = true,
            "Alt" if !has_alt => has_alt = true,
            "Shift" if !has_shift => has_shift = true,
            other => {
                return Err(ShortcutError::Invalid(format!(
                    "duplicate modifier: {other}"
                )));
            }
        }
    }
    let mut tokens: Vec<String> = Vec::new();
    if has_mod {
        tokens.push("Mod".to_string());
    }
    if has_ctrl {
        tokens.push("Ctrl".to_string());
    }
    if has_alt {
        tokens.push("Alt".to_string());
    }
    if has_shift {
        tokens.push("Shift".to_string());
    }
    tokens.push(key);
    Ok(tokens.join("+"))
}

/// 按作用域校验并归一化组合键：返回可持久化的规范文本。
pub fn validate_accelerator(raw: &str, scope: ShortcutScope) -> Result<String, ShortcutError> {
    validate_accelerator_for(raw, scope, ShortcutPlatform::current())
}

// 按指定平台语义校验组合键；保存仍返回原始规范文本，平台折算只用于判定。
fn validate_accelerator_for(
    raw: &str,
    scope: ShortcutScope,
    platform: ShortcutPlatform,
) -> Result<String, ShortcutError> {
    let normalized = normalize_accelerator(raw)?;
    let canonical = platform_equivalent_key(&normalized, platform)?;
    let parts: Vec<&str> = normalized.split('+').collect();
    let modifier_count = parts.len().saturating_sub(1);
    let key = parts.last().copied().unwrap_or_default();
    if scope == ShortcutScope::Global && modifier_count == 0 {
        return Err(ShortcutError::ModifierRequired(
            "global shortcut requires at least one modifier".to_string(),
        ));
    }
    if scope == ShortcutScope::InApp && modifier_count == 0 && !is_function_key(key) {
        return Err(ShortcutError::ModifierRequired(
            "shortcut requires at least one modifier or a function key".to_string(),
        ));
    }
    let reserved = reserved_accelerators(platform)
        .iter()
        .any(|item| platform_equivalent_key(item, platform).is_ok_and(|value| value == canonical));
    if reserved {
        return Err(ShortcutError::Reserved(format!(
            "system reserved shortcut is not allowed: {normalized}"
        )));
    }
    Ok(normalized)
}

/// 校验整组绑定行：组合键格式、同组重复、事件存在与数量上限；返回归一化后的副本。
pub fn validate_bindings(
    scope: ShortcutScope,
    bindings: Vec<ShortcutBinding>,
    allowed_events: &HashSet<String>,
) -> Result<Vec<ShortcutBinding>, ShortcutError> {
    validate_bindings_for(scope, bindings, allowed_events, ShortcutPlatform::current())
}

// 按指定平台语义校验整组绑定：重复判定使用平台等价键，非 macOS 上 Mod+X 与 Ctrl+X 视为同一组合。
fn validate_bindings_for(
    scope: ShortcutScope,
    bindings: Vec<ShortcutBinding>,
    allowed_events: &HashSet<String>,
    platform: ShortcutPlatform,
) -> Result<Vec<ShortcutBinding>, ShortcutError> {
    if bindings.len() > MAX_BINDINGS_PER_SCOPE {
        return Err(ShortcutError::LimitExceeded(format!(
            "at most {MAX_BINDINGS_PER_SCOPE} bindings are allowed per group"
        )));
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut output: Vec<ShortcutBinding> = Vec::with_capacity(bindings.len());
    for binding in bindings {
        let accelerator = validate_accelerator_for(&binding.accelerator, scope, platform)?;
        let canonical = platform_equivalent_key(&accelerator, platform)?;
        if !seen.insert(canonical) {
            return Err(ShortcutError::Duplicate(format!(
                "duplicate shortcut: {accelerator}"
            )));
        }
        if binding.events.is_empty() {
            return Err(ShortcutError::EventInvalid(format!(
                "shortcut {accelerator} must trigger at least one event"
            )));
        }
        if binding.events.len() > MAX_EVENTS_PER_BINDING {
            return Err(ShortcutError::LimitExceeded(format!(
                "shortcut {accelerator} may trigger at most {MAX_EVENTS_PER_BINDING} events"
            )));
        }
        let mut events: Vec<String> = Vec::with_capacity(binding.events.len());
        for event in binding.events {
            let trimmed = event.trim();
            if trimmed.is_empty() {
                return Err(ShortcutError::EventInvalid(format!(
                    "shortcut {accelerator} contains an empty event id"
                )));
            }
            if !allowed_events.contains(trimmed) {
                return Err(ShortcutError::EventInvalid(format!(
                    "unknown event for {accelerator}: {trimmed}"
                )));
            }
            if !events.iter().any(|item| item == trimmed) {
                events.push(trimmed.to_string());
            }
        }
        output.push(ShortcutBinding {
            accelerator,
            events,
            enabled: binding.enabled,
        });
    }
    Ok(output)
}

/// `shortcuts.json` 的落盘结构。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
struct ShortcutFile {
    /// 文件版本号，当前为 1。
    #[serde(default = "default_version")]
    version: u32,
    /// 全局快捷键行。
    #[serde(default)]
    global: Vec<ShortcutBinding>,
    /// 应用内快捷键行。
    #[serde(default)]
    in_app: Vec<ShortcutBinding>,
}

// 默认文件版本。
fn default_version() -> u32 {
    1
}

impl ShortcutFile {
    // 新建文件时的初始内容：全局为空，应用内带预置行。
    fn with_defaults() -> Self {
        Self {
            version: 1,
            global: Vec::new(),
            in_app: default_in_app_bindings(),
        }
    }
}

/// 快捷键绑定存储：只由 Core 单线程访问（外层由 `CoreRuntime` 的互斥锁保护），写盘成功后再替换内存。
pub struct ShortcutStore {
    /// `shortcuts.json` 的落盘路径。
    path: PathBuf,
    /// 当前绑定镜像。
    data: ShortcutFile,
    /// 加载阶段发现损坏或读取失败时的警告文本。
    load_warning: Option<String>,
}

impl ShortcutStore {
    /// 从磁盘加载绑定；文件缺失或损坏时回退默认值并记录警告。
    pub fn load(path: PathBuf) -> Self {
        let existed = path.exists();
        let (mut data, warning) = load_json_or_default::<ShortcutFile>(&path, "shortcut bindings");
        let load_warning = if !existed || warning.is_some() {
            data = ShortcutFile::with_defaults();
            warning
        } else {
            data.version = 1;
            None
        };
        Self {
            path,
            data,
            load_warning,
        }
    }

    /// 绑定文件路径。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 加载阶段的警告文本。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 当前全局绑定行快照。
    pub fn global(&self) -> Vec<ShortcutBinding> {
        self.data.global.clone()
    }

    /// 当前应用内绑定行快照。
    pub fn in_app(&self) -> Vec<ShortcutBinding> {
        self.data.in_app.clone()
    }

    /// 启用的全局绑定行：供宿主注册系统热键。
    pub fn enabled_global(&self) -> Vec<ShortcutBinding> {
        self.data
            .global
            .iter()
            .filter(|binding| binding.enabled)
            .cloned()
            .collect()
    }

    /// 更新绑定：传了哪组就整组替换哪组；校验通过并落盘成功后才替换内存。
    pub fn update(
        &mut self,
        global: Option<Vec<ShortcutBinding>>,
        in_app: Option<Vec<ShortcutBinding>>,
        allowed_global: &HashSet<String>,
        allowed_in_app: &HashSet<String>,
    ) -> anyhow::Result<()> {
        if global.is_none() && in_app.is_none() {
            return Err(ShortcutError::Invalid(
                "at least one shortcut group is required".to_string(),
            )
            .into_cogx_error()
            .into());
        }
        let mut next = self.data.clone();
        if let Some(rows) = global {
            next.global = validate_bindings(ShortcutScope::Global, rows, allowed_global)
                .map_err(ShortcutError::into_cogx_error)?;
        }
        if let Some(rows) = in_app {
            next.in_app = validate_bindings(ShortcutScope::InApp, rows, allowed_in_app)
                .map_err(ShortcutError::into_cogx_error)?;
        }
        next.version = default_version();
        write_json_atomic(&self.path, &next)?;
        self.data = next;
        Ok(())
    }

    /// 恢复默认：全局清空、应用内恢复预置行；先落盘再替换内存。
    pub fn reset(&mut self) -> anyhow::Result<()> {
        let next = ShortcutFile::with_defaults();
        write_json_atomic(&self.path, &next)?;
        self.data = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
