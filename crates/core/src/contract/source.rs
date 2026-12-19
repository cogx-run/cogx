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

/// 挂载源视图：本地目录登记信息与当前扫描到的插件列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MountSourceView {
    /// 挂载源标识 `mount-<32hex>`。
    pub source_id: SourceId,
    /// 登记的本地目录绝对路径。
    pub path: String,
    /// 目录当前是否存在且可访问。
    pub available: bool,
    /// 目录中扫描到的插件，按插件名排序。
    pub plugins: Vec<MountPluginView>,
    /// 登记时间（Unix 毫秒）。
    pub created_at: i64,
    /// 最近一次扫描更新时间（Unix 毫秒）。
    pub updated_at: i64,
}

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::MountPluginView;
    use super::MountSourceView;
    use crate::contract::identifiers::PluginName;
    use crate::contract::identifiers::SourceId;

    // 覆盖：挂载源视图 JSON 字段与契约一致，可往返解析。
    #[test]
    fn mount_source_view_round_trips() -> anyhow::Result<()> {
        let view = MountSourceView {
            source_id: SourceId::parse("mount-0123456789abcdef0123456789abcdef")?,
            path: "/tmp/dev".to_string(),
            available: true,
            plugins: vec![MountPluginView {
                plugin_name: PluginName::parse("demo")?,
                title: "Demo".to_string(),
                version: "1.0.0".to_string(),
                description: "desc".to_string(),
            }],
            created_at: 100,
            updated_at: 200,
        };
        let value = serde_json::to_value(&view)?;
        assert_eq!(value["source_id"], "mount-0123456789abcdef0123456789abcdef");
        assert_eq!(value["plugins"][0]["plugin_name"], "demo");
        assert_eq!(value["available"], true);
        let parsed: MountSourceView = serde_json::from_value(value)?;
        assert_eq!(parsed, view);
        Ok(())
    }
}
