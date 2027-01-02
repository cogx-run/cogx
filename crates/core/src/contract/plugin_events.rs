//! 插件宿主事件：宿主推给运行中插件的保留事件及其载荷结构。
//!
//! 载荷结构同时是 Rust 推送端的序列化来源与 `frontend/plugin-api/src/plugin-events.generated.d.ts`
//! 的类型来源：推送侧用结构体构造数据，导出测试用同一批结构体生成 TypeScript 声明，两边不会漂移。

use serde::Serialize;
use ts_rs::TS;

use super::auth::AuthRecord;
use super::control::UiLanguage;
use super::events::PLUGIN_EVENT_CONFIG_CHANGE;
use super::events::PLUGIN_EVENT_INSTANCE_CHANGE;
use super::events::PLUGIN_EVENT_NOTIFY_CLICK;
use super::events::PLUGIN_EVENT_VISIBILITY_CHANGE;

/// `visibility-change` 载荷：页面可见性翻转后的最新状态。
#[derive(Debug, Clone, Serialize, TS)]
pub struct PluginVisibilityChangePayload {
    /// 页面当前是否可见。
    pub visible: bool,
}

/// `config-change` 载荷：发生变化配置的顶层键列表。
#[derive(Debug, Clone, Serialize, TS)]
pub struct PluginConfigChangePayload {
    /// 发生变化的配置顶层键，按字典序输出。
    pub changes: Vec<String>,
}

/// `instance-change` 的变化字段：语言与授权。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum PluginInstanceChangeField {
    /// `cogx.instance.language` 变化。
    Language,
    /// `cogx.instance.auth` 变化。
    Auth,
}

impl PluginInstanceChangeField {
    /// 载荷里的稳定字段文本。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::Auth => "auth",
        }
    }
}

/// `instance-change` 载荷：变化字段名与对应新值，未变化字段不出现。
#[derive(Debug, Clone, Serialize, TS)]
pub struct PluginInstanceChangePayload {
    /// 本轮发生变化的字段列表。
    pub changes: Vec<PluginInstanceChangeField>,
    /// 语言新值；仅 `changes` 含 `language` 时出现。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub language: Option<UiLanguage>,
    /// 授权新值；仅 `changes` 含 `auth` 时出现。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub auth: Option<AuthRecord>,
}

impl PluginInstanceChangePayload {
    /// 构造语言变化载荷。
    pub fn language(language: UiLanguage) -> Self {
        Self {
            changes: vec![PluginInstanceChangeField::Language],
            language: Some(language),
            auth: None,
        }
    }

    /// 构造授权变化载荷。
    pub fn auth(auth: AuthRecord) -> Self {
        Self {
            changes: vec![PluginInstanceChangeField::Auth],
            language: None,
            auth: Some(auth),
        }
    }
}

/// 宿主推给插件的单个保留事件声明。
pub struct PluginHostEventSpec {
    /// wire 事件名。
    pub name: &'static str,
    /// 载荷 TypeScript 类型表达式（与 Rust 载荷结构对应）。
    pub payload: &'static str,
    /// 一句话用途摘要。
    pub summary: &'static str,
}

/// 插件可订阅的宿主保留事件清单；`cogx.on` 的类型收窄与校验都从这里来。
pub const PLUGIN_HOST_EVENTS: &[PluginHostEventSpec] = &[
    PluginHostEventSpec {
        name: PLUGIN_EVENT_VISIBILITY_CHANGE,
        payload: "PluginVisibilityChangePayload",
        summary: "页面可见性翻转",
    },
    PluginHostEventSpec {
        name: PLUGIN_EVENT_CONFIG_CHANGE,
        payload: "PluginConfigChangePayload",
        summary: "插件配置发生变化",
    },
    PluginHostEventSpec {
        name: PLUGIN_EVENT_INSTANCE_CHANGE,
        payload: "PluginInstanceChangePayload",
        summary: "实例语言或授权发生变化",
    },
    PluginHostEventSpec {
        name: PLUGIN_EVENT_NOTIFY_CLICK,
        payload: "PluginHostEventJson",
        summary: "用户点击了插件发出的通知卡，载荷为通知时传入的原始 data",
    },
];

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::PLUGIN_HOST_EVENTS;
    use super::PluginConfigChangePayload;
    use super::PluginHostEventSpec;
    use super::PluginInstanceChangeField;
    use super::PluginInstanceChangePayload;
    use super::PluginVisibilityChangePayload;
    use crate::contract::AuthRecord;
    use crate::contract::UiLanguage;
    use ts_rs::TS;

    // 覆盖：事件表里的每个事件名与标识符保留清单一致，摘要与载荷类型非空。
    #[test]
    fn host_event_table_matches_reserved_names() {
        for event in crate::contract::PLUGIN_RESERVED_EVENTS {
            assert!(
                PLUGIN_HOST_EVENTS.iter().any(|spec| spec.name == event),
                "reserved event {event} missing from PLUGIN_HOST_EVENTS"
            );
        }
        for spec in PLUGIN_HOST_EVENTS {
            assert!(
                crate::contract::PLUGIN_RESERVED_EVENTS.contains(&spec.name),
                "host event {} is not in reserved list",
                spec.name
            );
            assert!(!spec.summary.is_empty(), "{} missing summary", spec.name);
            assert!(!spec.payload.is_empty(), "{} missing payload", spec.name);
        }
    }

    // 覆盖：载荷序列化字段与 TypeScript 声明一致（字段名、可选字段省略）。
    #[test]
    fn payload_serialization_matches_declaration() -> anyhow::Result<()> {
        let visible = serde_json::to_value(PluginVisibilityChangePayload { visible: true })?;
        assert_eq!(visible, serde_json::json!({ "visible": true }));

        let config = serde_json::to_value(PluginConfigChangePayload {
            changes: vec!["theme".to_string()],
        })?;
        assert_eq!(config, serde_json::json!({ "changes": ["theme"] }));

        let language =
            serde_json::to_value(PluginInstanceChangePayload::language(UiLanguage::ZhCn))?;
        assert_eq!(
            language,
            serde_json::json!({ "changes": ["language"], "language": "zh-cn" })
        );

        let auth = serde_json::to_value(PluginInstanceChangePayload::auth(AuthRecord::default()))?;
        assert_eq!(auth["changes"], serde_json::json!(["auth"]));
        assert!(auth.get("auth").is_some());
        assert!(auth.get("language").is_none());

        // 声明文本包含同名载荷类型，确保 TS 侧类型与 Rust 字段同源。
        let declaration = <PluginInstanceChangePayload as TS>::decl(&ts_rs::Config::default());
        assert!(declaration.contains("PluginInstanceChangePayload"));
        assert!(declaration.contains("changes"));
        assert!(declaration.contains("language"));
        Ok(())
    }

    // 覆盖：导出插件宿主事件声明到 plugin-api，供 cogx.d.ts 拼接与 `cogx.on` 类型收窄。
    #[test]
    fn export_bindings_plugin_events() -> anyhow::Result<()> {
        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("frontend")
            .join("plugin-api")
            .join("src");
        std::fs::create_dir_all(&directory)?;
        let config = ts_rs::Config::default();
        // 载荷引用的公共类型以 PluginHostEvent 前缀内联重命名，避免与公开类型的同名声明冲突。
        let renames = [
            ("UiLanguage", "PluginHostEventLanguage"),
            ("AuthRecord", "PluginHostEventAuthRecord"),
            ("WorkspaceGrants", "PluginHostEventWorkspaceGrants"),
            ("CspGrants", "PluginHostEventCspGrants"),
        ];
        let mut declarations = vec![
            <PluginVisibilityChangePayload as TS>::decl(&config),
            <PluginConfigChangePayload as TS>::decl(&config),
            <PluginInstanceChangeField as TS>::decl(&config),
            <PluginInstanceChangePayload as TS>::decl(&config),
            <crate::contract::UiLanguage as TS>::decl(&config),
            <AuthRecord as TS>::decl(&config),
            <crate::contract::WorkspaceGrants as TS>::decl(&config),
            <crate::contract::CspGrants as TS>::decl(&config),
        ];
        for declaration in &mut declarations {
            for (from, to) in renames {
                *declaration = declaration.replace(from, to);
            }
        }
        let mut output = String::new();
        output.push_str("// 由 Rust 插件宿主事件契约自动生成，禁止手改。\n\n");
        output.push_str("type PluginHostEventJson =\n");
        output.push_str("  | string\n  | number\n  | boolean\n  | PluginHostEventJson[]\n");
        output.push_str("  | { [key: string]: PluginHostEventJson }\n  | null;\n\n");
        for declaration in &declarations {
            output.push_str(declaration);
            output.push_str("\n\n");
        }
        output.push_str("interface PluginHostEventMap {\n");
        for PluginHostEventSpec { name, payload, .. } in PLUGIN_HOST_EVENTS {
            output.push_str(&format!("  \"{name}\": {payload};\n"));
        }
        output.push_str("}\n\n");
        output.push_str("type PluginHostEventName = keyof PluginHostEventMap;\n");
        std::fs::write(directory.join("plugin-events.generated.d.ts"), output)?;
        Ok(())
    }
}
