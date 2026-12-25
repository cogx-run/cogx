use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::error::ErrorCode;
use super::identifiers::{PluginId, PluginName, SourceId};

/// 源码导入候选的资源类型：当前支持插件与主题，不支持 UI、合集与工作区模板。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ImportResourceKind {
    /// 插件。
    Plugin,
    /// 主题。
    Theme,
}

/// 导入候选资源：扫描出的类型、原始名字、预清洗名字与可展示标题。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportCandidateView {
    /// 候选资源类型。
    pub kind: ImportResourceKind,
    /// 目录名、包名、文件名或标题。
    pub original_name: String,
    /// 预清洗后的资源名（插件目录名或主题目录名）；最终名在导入时结合工作区已有资源追号决定。
    pub resource_name: String,
    /// 解析出的展示标题：单 HTML 取页面标题，主题取 `meta.json.title`，其它候选可空。
    pub title: Option<String>,
}

/// 导入结果里的单个插件映射：原始名字与落盘后的最终身份。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportedPluginView {
    /// 扫描出的原始名字。
    pub original_name: String,
    /// 最终插件标识 `local.<plugin_name>`。
    pub plugin_id: PluginId,
    /// 插件来源；导入固定 `local`。
    pub source: SourceId,
    /// 最终落盘的插件名。
    pub plugin_name: PluginName,
}

/// 导入结果里的单个主题映射：原始名字与落盘后的最终身份。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportedThemeView {
    /// 扫描出的原始名字。
    pub original_name: String,
    /// 最终主题标识 `local.<theme_name>`。
    pub theme_id: String,
    /// 主题来源；导入固定 `local`。
    pub source: SourceId,
    /// 最终落盘的主题名。
    pub theme_name: PluginName,
}

/// 单个本地路径创建导入会话的结果；批量时每项独立成功或失败。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportPathOutcomeView {
    /// 调用方传入的原始本地路径。
    pub path: String,
    /// 是否成功创建暂存会话。
    pub ok: bool,
    /// 成功时的暂存会话 ID；失败为空。
    pub staging_id: Option<String>,
    /// 失败时的稳定错误码；成功为空。
    pub error_code: Option<ErrorCode>,
    /// 失败时的诊断说明；成功为空。
    pub error_message: Option<String>,
}

/// 单个上传项的导入结果；批量导入时每项独立成功或失败。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportOutcomeView {
    /// 对应的上传会话 ID。
    pub staging_id: String,
    /// 源文件名、目录名或标题。
    pub source_name: String,
    /// 是否导入成功（至少导入一个插件或主题）。
    pub ok: bool,
    /// 失败时的稳定错误码；成功为空。
    pub error_code: Option<ErrorCode>,
    /// 失败时的诊断说明；成功为空。
    pub error_message: Option<String>,
    /// 成功导入的插件映射；失败时为空。
    pub plugins: Vec<ImportedPluginView>,
    /// 成功导入的主题映射；失败时为空。
    pub themes: Vec<ImportedThemeView>,
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::ImportCandidateView;
    use super::ImportOutcomeView;
    use super::ImportResourceKind;
    use super::ImportedPluginView;
    use super::ImportedThemeView;
    use crate::contract::error::ErrorCode;
    use crate::contract::identifiers::PluginId;
    use crate::contract::identifiers::PluginName;
    use crate::contract::identifiers::SourceId;

    // 覆盖：导入成功结果字段与 JSON 契约一致，可选错误字段为 null。
    #[test]
    fn import_outcome_serializes_success_fields() -> anyhow::Result<()> {
        let outcome = ImportOutcomeView {
            staging_id: "0123456789abcdef0123456789abcdef".to_string(),
            source_name: "demo.zip".to_string(),
            ok: true,
            error_code: None,
            error_message: None,
            plugins: vec![ImportedPluginView {
                original_name: "我的工具".to_string(),
                plugin_id: PluginId::parse("local.wo-de-gong-ju")?,
                source: SourceId::local(),
                plugin_name: PluginName::parse("wo-de-gong-ju")?,
            }],
            themes: vec![ImportedThemeView {
                original_name: "暖色".to_string(),
                theme_id: "local.warm-theme".to_string(),
                source: SourceId::local(),
                theme_name: PluginName::parse("warm-theme")?,
            }],
        };
        let value = serde_json::to_value(&outcome)?;
        assert_eq!(value["ok"], true);
        assert!(value["error_code"].is_null());
        assert!(value["error_message"].is_null());
        assert_eq!(value["plugins"][0]["plugin_id"], "local.wo-de-gong-ju");
        assert_eq!(value["plugins"][0]["source"], "local");
        assert_eq!(value["themes"][0]["theme_id"], "local.warm-theme");
        assert_eq!(value["themes"][0]["source"], "local");
        let parsed: ImportOutcomeView = serde_json::from_value(value)?;
        assert_eq!(parsed, outcome);
        Ok(())
    }

    // 覆盖：导入失败结果携带错误码与说明；候选视图字段可往返。
    #[test]
    fn import_outcome_serializes_failure_and_candidate() -> anyhow::Result<()> {
        let outcome = ImportOutcomeView {
            staging_id: "0123456789abcdef0123456789abcdef".to_string(),
            source_name: "plain".to_string(),
            ok: false,
            error_code: Some(ErrorCode::InvalidArgument),
            error_message: Some("no plugin or theme detected".to_string()),
            plugins: Vec::new(),
            themes: Vec::new(),
        };
        let value = serde_json::to_value(&outcome)?;
        assert_eq!(value["error_code"], "INVALID_ARGUMENT");
        assert_eq!(value["error_message"], "no plugin or theme detected");
        assert_eq!(value["plugins"], serde_json::json!([]));
        assert_eq!(value["themes"], serde_json::json!([]));

        let candidate = ImportCandidateView {
            kind: ImportResourceKind::Plugin,
            original_name: "我的工具".to_string(),
            resource_name: "wo-de-gong-ju".to_string(),
            title: Some("我的工具".to_string()),
        };
        let parsed: ImportCandidateView =
            serde_json::from_str(&serde_json::to_string(&candidate)?)?;
        assert_eq!(parsed, candidate);
        Ok(())
    }
}
