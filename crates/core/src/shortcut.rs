//! 快捷键：组合键归一化与校验、可绑定事件静态目录、绑定存储 `~/.cogx_global/shortcuts.json`。
//!
//! 只存用户当前绑定；读取缺失或损坏时回退默认值（全局为空、应用内为工作区主窗预置行）；
//! 更新先校验整组再原子写盘，写盘成功后才替换内存镜像。

use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::Deserialize;
use serde::Serialize;

use crate::contract::ShortcutBinding;
use crate::contract::ShortcutEventView;
use crate::contract::ShortcutScope;
use crate::error::CogxError;
use crate::file::load_json_or_default;
use crate::file::write_json_atomic;
use crate::lock_recover;

/// 一条绑定行最多同时触发的事件数。
pub const MAX_EVENTS_PER_BINDING: usize = 8;
/// 每一组最多绑定的行数。
pub const MAX_BINDINGS_PER_SCOPE: usize = 64;
/// 组合键文本最大长度。
pub const MAX_ACCELERATOR_LEN: usize = 48;

/// 系统保留组合（归一化后的形式）：保存时直接拒绝。
const RESERVED_ACCELERATORS: [&str; 6] = [
    "Mod+Tab",
    "Alt+Tab",
    "Mod+Space",
    "Mod+L",
    "Alt+F4",
    "Ctrl+Alt+Delete",
];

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
        id: "host.control.open",
        scope: ShortcutScope::Global,
        group: "host",
        title: "打开控制中心",
        description: "显示并聚焦 CogX 控制中心",
        recommended: Some("Ctrl+Alt+Space"),
    },
    ShortcutEventSpec {
        id: "host.workshop.open",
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
            available: true,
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
    format!("plugin:{plugin_id}:{shortcut_id}")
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
pub fn normalize_accelerator(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_ACCELERATOR_LEN {
        return Err("accelerator must be 1 to 48 characters".to_string());
    }
    let parts: Vec<&str> = trimmed.split('+').map(str::trim).collect();
    if parts.iter().any(|part| part.is_empty()) {
        return Err("accelerator contains an empty part".to_string());
    }
    let Some((key_raw, modifier_raws)) = parts.split_last() else {
        return Err("accelerator is empty".to_string());
    };
    let key = normalize_key(key_raw).ok_or_else(|| format!("unsupported key: {key_raw}"))?;
    let mut has_mod = false;
    let mut has_ctrl = false;
    let mut has_alt = false;
    let mut has_shift = false;
    for raw_modifier in modifier_raws {
        match normalize_modifier(raw_modifier)
            .ok_or_else(|| format!("unsupported modifier: {raw_modifier}"))?
        {
            "Mod" if !has_mod => has_mod = true,
            "Ctrl" if !has_ctrl => has_ctrl = true,
            "Alt" if !has_alt => has_alt = true,
            "Shift" if !has_shift => has_shift = true,
            other => return Err(format!("duplicate modifier: {other}")),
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
pub fn validate_accelerator(raw: &str, scope: ShortcutScope) -> Result<String, String> {
    let normalized = normalize_accelerator(raw)?;
    let parts: Vec<&str> = normalized.split('+').collect();
    let modifier_count = parts.len().saturating_sub(1);
    let key = parts.last().copied().unwrap_or_default();
    if scope == ShortcutScope::Global && modifier_count == 0 {
        return Err("global shortcut requires at least one modifier".to_string());
    }
    if scope == ShortcutScope::InApp && modifier_count == 0 && !is_function_key(key) {
        return Err("shortcut requires at least one modifier or a function key".to_string());
    }
    if RESERVED_ACCELERATORS.contains(&normalized.as_str()) {
        return Err(format!(
            "system reserved shortcut is not allowed: {normalized}"
        ));
    }
    Ok(normalized)
}

/// 校验整组绑定行：组合键格式、同组重复、事件存在与数量上限；返回归一化后的副本。
pub fn validate_bindings(
    scope: ShortcutScope,
    bindings: Vec<ShortcutBinding>,
    allowed_events: &HashSet<String>,
) -> Result<Vec<ShortcutBinding>, String> {
    if bindings.len() > MAX_BINDINGS_PER_SCOPE {
        return Err(format!(
            "at most {MAX_BINDINGS_PER_SCOPE} bindings are allowed per group"
        ));
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut output: Vec<ShortcutBinding> = Vec::with_capacity(bindings.len());
    for binding in bindings {
        let accelerator = validate_accelerator(&binding.accelerator, scope)?;
        if !seen.insert(accelerator.clone()) {
            return Err(format!("duplicate shortcut: {accelerator}"));
        }
        if binding.events.is_empty() {
            return Err(format!(
                "shortcut {accelerator} must trigger at least one event"
            ));
        }
        if binding.events.len() > MAX_EVENTS_PER_BINDING {
            return Err(format!(
                "shortcut {accelerator} may trigger at most {MAX_EVENTS_PER_BINDING} events"
            ));
        }
        let mut events: Vec<String> = Vec::with_capacity(binding.events.len());
        for event in binding.events {
            let trimmed = event.trim();
            if trimmed.is_empty() {
                return Err(format!("shortcut {accelerator} contains an empty event id"));
            }
            if !allowed_events.contains(trimmed) {
                return Err(format!("unknown event for {accelerator}: {trimmed}"));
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

/// 快捷键绑定存储：路径与内存镜像收在一处，写盘成功后再替换内存。
#[derive(Debug)]
pub struct ShortcutStore {
    /// `shortcuts.json` 的落盘路径。
    path: PathBuf,
    /// 当前绑定镜像。
    data: Mutex<ShortcutFile>,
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
            data: Mutex::new(data),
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
        lock_recover(&self.data).global.clone()
    }

    /// 当前应用内绑定行快照。
    pub fn in_app(&self) -> Vec<ShortcutBinding> {
        lock_recover(&self.data).in_app.clone()
    }

    /// 启用的全局绑定行：供宿主注册系统热键。
    pub fn enabled_global(&self) -> Vec<ShortcutBinding> {
        lock_recover(&self.data)
            .global
            .iter()
            .filter(|binding| binding.enabled)
            .cloned()
            .collect()
    }

    /// 更新绑定：传了哪组就整组替换哪组；校验通过并落盘成功后才替换内存。
    pub fn update(
        &self,
        global: Option<Vec<ShortcutBinding>>,
        in_app: Option<Vec<ShortcutBinding>>,
        allowed_global: &HashSet<String>,
        allowed_in_app: &HashSet<String>,
    ) -> anyhow::Result<()> {
        if global.is_none() && in_app.is_none() {
            return Err(
                CogxError::invalid_argument("at least one shortcut group is required").into(),
            );
        }
        let mut guard = lock_recover(&self.data);
        let mut next = guard.clone();
        if let Some(rows) = global {
            next.global = validate_bindings(ShortcutScope::Global, rows, allowed_global)
                .map_err(CogxError::invalid_argument)?;
        }
        if let Some(rows) = in_app {
            next.in_app = validate_bindings(ShortcutScope::InApp, rows, allowed_in_app)
                .map_err(CogxError::invalid_argument)?;
        }
        next.version = default_version();
        write_json_atomic(&self.path, &next)?;
        *guard = next;
        Ok(())
    }

    /// 恢复默认：全局清空、应用内恢复预置行；先落盘再替换内存。
    pub fn reset(&self) -> anyhow::Result<()> {
        let mut guard = lock_recover(&self.data);
        let next = ShortcutFile::with_defaults();
        write_json_atomic(&self.path, &next)?;
        *guard = next;
        Ok(())
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::create_temp_root;
    use cogx_fs as fs;

    // 组合键归一化：修饰键按固定顺序输出，别名折叠到规范名。
    #[test]
    fn normalizes_accelerator_modifiers_and_keys() {
        assert_eq!(normalize_accelerator("shift+mod+b").unwrap(), "Mod+Shift+B");
        assert_eq!(
            normalize_accelerator("ctrl+alt+space").unwrap(),
            "Ctrl+Alt+Space"
        );
        assert_eq!(
            normalize_accelerator("CommandOrControl+Tab").unwrap(),
            "Mod+Tab"
        );
        assert!(normalize_accelerator("Mod+UnknownKey").is_err());
        assert!(normalize_accelerator("Ctrl+Ctrl+A").is_err());
    }

    // 作用域校验：全局必须带修饰键，保留组合与非法键拒绝，应用内允许功能键。
    #[test]
    fn validates_accelerator_by_scope_and_reserved_list() {
        assert!(validate_accelerator("Ctrl+Alt+T", ShortcutScope::Global).is_ok());
        assert!(validate_accelerator("K", ShortcutScope::Global).is_err());
        assert!(validate_accelerator("Mod+Tab", ShortcutScope::Global).is_err());
        assert_eq!(
            validate_accelerator("F5", ShortcutScope::InApp).unwrap(),
            "F5"
        );
        assert!(validate_accelerator("K", ShortcutScope::InApp).is_err());
    }

    // 整组校验：拒绝重复组合键、空事件、未知事件与超过上限的事件数。
    #[test]
    fn rejects_duplicate_and_unknown_bindings() -> anyhow::Result<()> {
        let mut allowed: HashSet<String> = HashSet::new();
        allowed.insert("host.control.open".to_string());
        let duplicate = vec![
            ShortcutBinding {
                accelerator: "Ctrl+Alt+A".to_string(),
                events: vec!["host.control.open".to_string()],
                enabled: true,
            },
            ShortcutBinding {
                accelerator: "ctrl+alt+a".to_string(),
                events: vec!["host.control.open".to_string()],
                enabled: true,
            },
        ];
        assert!(validate_bindings(ShortcutScope::Global, duplicate, &allowed).is_err());
        let unknown = vec![ShortcutBinding {
            accelerator: "Ctrl+Alt+B".to_string(),
            events: vec!["host.unknown".to_string()],
            enabled: true,
        }];
        assert!(validate_bindings(ShortcutScope::Global, unknown, &allowed).is_err());
        let empty = vec![ShortcutBinding {
            accelerator: "Ctrl+Alt+C".to_string(),
            events: Vec::new(),
            enabled: true,
        }];
        assert!(validate_bindings(ShortcutScope::Global, empty, &allowed).is_err());
        Ok(())
    }

    // 存储：缺失时回退默认（全局为空、应用内带预置行），更新先落盘再换内存且重启后可读。
    #[test]
    fn store_round_trips_and_defaults() -> anyhow::Result<()> {
        let root = create_temp_root("shortcut-store")?;
        let path = root.join("shortcuts.json");
        let store = ShortcutStore::load(path.clone());
        assert!(store.global().is_empty());
        assert_eq!(store.in_app(), default_in_app_bindings());

        let mut allowed = static_event_ids(ShortcutScope::Global);
        allowed.insert("plugin:local.demo:toggle".to_string());
        store.update(
            Some(vec![ShortcutBinding {
                accelerator: "ctrl+alt+t".to_string(),
                events: vec![
                    "host.control.open".to_string(),
                    "plugin:local.demo:toggle".to_string(),
                ],
                enabled: true,
            }]),
            None,
            &allowed,
            &static_event_ids(ShortcutScope::InApp),
        )?;
        assert_eq!(store.global()[0].accelerator, "Ctrl+Alt+T");
        let reloaded = ShortcutStore::load(path.clone());
        assert_eq!(reloaded.global().len(), 1);
        assert_eq!(reloaded.global()[0].events.len(), 2);

        assert!(
            store
                .update(Some(Vec::new()), None, &allowed, &HashSet::new())
                .is_ok()
        );
        store.reset()?;
        assert!(store.global().is_empty());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 插件元数据解析：shortcuts 只保留合法条目，非法作用域/键名/重复 id 被忽略或降级。
    #[test]
    fn parses_plugin_shortcuts_meta() -> anyhow::Result<()> {
        use crate::contract::PluginName;
        use crate::contract::PluginShortcutScope;
        let name = PluginName::parse("demo")?;
        let html = r#"<html><head><script id="cogx-meta" type="application/json">
        { "shortcuts": [
            { "id": "toggle", "title": "开始 / 暂停", "scope": "global", "default": "ctrl+alt+t" },
            { "id": "reset", "scope": "plugin" },
            { "id": "toggle", "title": "重复" },
            { "id": "Bad Id", "title": "非法" },
            { "id": "badkey", "default": "Ctrl+NotAKey" }
        ] }
        </script></head></html>"#;
        let meta = crate::plugin::meta::parse_index_meta(&name, html.as_bytes());
        assert_eq!(meta.shortcuts.len(), 3);
        assert_eq!(meta.shortcuts[0].id, "toggle");
        assert_eq!(meta.shortcuts[0].scope, PluginShortcutScope::Global);
        assert_eq!(meta.shortcuts[0].default.as_deref(), Some("Ctrl+Alt+T"));
        assert_eq!(meta.shortcuts[1].scope, PluginShortcutScope::Plugin);
        assert!(meta.shortcuts[1].default.is_none());
        assert!(meta.shortcuts[2].default.is_none());
        Ok(())
    }
}
