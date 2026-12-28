use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::identifiers::{PluginName, SourceId};

/// 挂载源里扫描到的一个插件摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MountPluginView {
    /// 插件目录名，同时是插件名。
    pub plugin_name: PluginName,
    /// 展示标题。
    pub title: String,
    /// 语义化版本。
    pub version: String,
    /// 一句话简介。
    pub description: String,
}

/// 挂载源里扫描到的一个主题摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MountThemeView {
    /// 主题目录名，同时是主题名。
    pub theme_name: PluginName,
    /// 展示标题。
    pub title: String,
    /// 语义化版本。
    pub version: String,
    /// 一句话简介。
    pub description: String,
}

/// 挂载源里扫描到的一个 UI 包摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MountUiView {
    /// UI 目录名，同时是 UI 名。
    pub ui_name: PluginName,
    /// 展示标题。
    pub title: String,
    /// 语义化版本。
    pub version: String,
    /// 一句话简介。
    pub description: String,
}

/// 挂载源视图：本地目录登记信息与当前扫描到的插件、主题与 UI 列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MountSourceView {
    /// 挂载源标识 `mount-<32hex>`。
    pub source_id: SourceId,
    /// 用户给挂载源起的名称；缺省使用目录名。
    pub title: String,
    /// 登记的本地目录绝对路径。
    pub path: String,
    /// 目录当前是否存在且可访问。
    pub available: bool,
    /// 目录中扫描到的插件，按插件名排序。
    pub plugins: Vec<MountPluginView>,
    /// 目录中扫描到的主题，按主题名排序。
    pub themes: Vec<MountThemeView>,
    /// 目录中扫描到的 UI 包，按 UI 名排序。
    pub uis: Vec<MountUiView>,
    /// 登记时间（Unix 毫秒）。
    pub created_at: i64,
    /// 最近一次扫描更新时间（Unix 毫秒）。
    pub updated_at: i64,
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::MountPluginView;
    use super::MountSourceView;
    use super::MountThemeView;
    use super::MountUiView;
    use crate::contract::identifiers::PluginName;
    use crate::contract::identifiers::SourceId;

    // 覆盖：挂载源视图 JSON 字段与契约一致，可往返解析。
    #[test]
    fn mount_source_view_round_trips() -> anyhow::Result<()> {
        let view = MountSourceView {
            source_id: SourceId::parse("mount-0123456789abcdef0123456789abcdef")?,
            title: "开发挂载源".to_string(),
            path: "/tmp/dev".to_string(),
            available: true,
            plugins: vec![MountPluginView {
                plugin_name: PluginName::parse("demo")?,
                title: "Demo".to_string(),
                version: "1.0.0".to_string(),
                description: "desc".to_string(),
            }],
            themes: vec![MountThemeView {
                theme_name: PluginName::parse("night")?,
                title: "Night".to_string(),
                version: "1.0.0".to_string(),
                description: "theme desc".to_string(),
            }],
            uis: vec![MountUiView {
                ui_name: PluginName::parse("origin")?,
                title: "Origin".to_string(),
                version: "1.0.0".to_string(),
                description: "ui desc".to_string(),
            }],
            created_at: 100,
            updated_at: 200,
        };
        let value = serde_json::to_value(&view)?;
        assert_eq!(value["source_id"], "mount-0123456789abcdef0123456789abcdef");
        assert_eq!(value["title"], "开发挂载源");
        assert_eq!(value["plugins"][0]["plugin_name"], "demo");
        assert_eq!(value["themes"][0]["theme_name"], "night");
        assert_eq!(value["uis"][0]["ui_name"], "origin");
        assert_eq!(value["available"], true);
        let parsed: MountSourceView = serde_json::from_value(value)?;
        assert_eq!(parsed, view);
        Ok(())
    }
}
