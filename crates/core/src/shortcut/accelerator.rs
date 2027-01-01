//! 组合键归一化与校验：键盘文本规范化、平台语义折算与整组绑定校验。

use std::collections::HashSet;

use crate::contract::ErrorCode;
use crate::contract::ShortcutBinding;
use crate::contract::ShortcutScope;
use crate::error::CogxError;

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

impl std::fmt::Display for ShortcutError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.message())
    }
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
pub(super) fn validate_accelerator_for(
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
pub(super) fn validate_bindings_for(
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
        let raw_accelerator = binding.accelerator.trim();
        // 空组合键表示尚未绑定的占位行或已清除快捷键的行，跳过组合键校验与重复判定。
        let accelerator = if raw_accelerator.is_empty() {
            String::new()
        } else {
            validate_accelerator_for(raw_accelerator, scope, platform)?
        };
        if !accelerator.is_empty() {
            let canonical = platform_equivalent_key(&accelerator, platform)?;
            if !seen.insert(canonical) {
                return Err(ShortcutError::Duplicate(format!(
                    "duplicate shortcut: {accelerator}"
                )));
            }
        }
        if binding.events.is_empty() && !accelerator.is_empty() {
            return Err(ShortcutError::EventInvalid(format!(
                "shortcut {accelerator} must trigger at least one event"
            )));
        }
        if binding.events.len() > MAX_EVENTS_PER_BINDING {
            return Err(ShortcutError::LimitExceeded(format!(
                "shortcut {accelerator} may trigger at most {MAX_EVENTS_PER_BINDING} events"
            )));
        }
        let label = if accelerator.is_empty() {
            "(unbound)"
        } else {
            accelerator.as_str()
        };
        let mut events: Vec<String> = Vec::with_capacity(binding.events.len());
        for event in binding.events {
            let trimmed = event.trim();
            if trimmed.is_empty() {
                return Err(ShortcutError::EventInvalid(format!(
                    "shortcut {label} contains an empty event id"
                )));
            }
            if !allowed_events.contains(trimmed) {
                return Err(ShortcutError::EventInvalid(format!(
                    "unknown event for {label}: {trimmed}"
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
