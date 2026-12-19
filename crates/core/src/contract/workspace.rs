use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::identifiers::WorkspaceId;

/// 全局工作区登记表里的一行记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceRecord {
    pub workspace_id: WorkspaceId,
    /// 用户可见的工作区名称，默认取目录名。
    #[serde(default)]
    pub name: String,
    /// 规范化后的绝对路径。
    #[serde(default)]
    pub path: String,
    /// 最近一次打开时间（Unix 毫秒）。
    #[serde(default)]
    pub last_opened_at: Option<i64>,
    /// 启动应用时是否自动打开。
    #[serde(default)]
    pub open_on_startup: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum DockEdge {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}

/// Dock 栏布局偏好。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct DockLayout {
    /// 是否已从主窗口拆出为独立窗口。
    pub detached: bool,
    /// 停靠边缘。
    pub edge: DockEdge,
}

/// 工作区偏好设置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct WorkspacePreferences {
    /// 应用更新后是否清空工作区内的插件授权记录。
    pub clear_auth_on_update: bool,
}

impl Default for WorkspacePreferences {
    fn default() -> Self {
        Self {
            clear_auth_on_update: true,
        }
    }
}

/// 主窗口位置与尺寸。
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct MainWindowState {
    /// 窗口左上角横坐标。
    pub x: f64,
    /// 窗口左上角纵坐标。
    pub y: f64,
    /// 窗口宽度。
    pub w: f64,
    /// 窗口高度。
    pub h: f64,
    /// 是否最大化。
    pub maximized: bool,
}

/// 工作区 `.cogx/workspace.json` 的元数据。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct WorkspaceMeta {
    /// 工作区主题色（十六进制字符串）。
    pub theme_color: Option<String>,
    /// 工作区首次创建时间（Unix 毫秒）。
    pub created_at: i64,
    pub dock_layout: DockLayout,
    pub preferences: WorkspacePreferences,
    /// 主窗口上次关闭时的状态；从未记录时为空。
    pub main_window: Option<MainWindowState>,
}

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::DockEdge;
    use super::DockLayout;
    use super::MainWindowState;
    use super::WorkspaceMeta;
    use super::WorkspacePreferences;
    use super::WorkspaceRecord;
    use crate::contract::identifiers::WorkspaceId;

    // 覆盖：工作区记录只给短 ID 时，其余可选字段落默认值。
    #[test]
    fn workspace_record_defaults_missing_optional_fields() -> anyhow::Result<()> {
        let record: WorkspaceRecord = serde_json::from_str("{\"workspace_id\":\"w-00\"}")?;
        assert_eq!(record.workspace_id, WorkspaceId::parse("w-00")?);
        assert_eq!(record.name, "");
        assert_eq!(record.path, "");
        assert_eq!(record.last_opened_at, None);
        assert!(!record.open_on_startup);

        let value = serde_json::to_value(&record)?;
        assert_eq!(
            value,
            serde_json::json!({
                "workspace_id": "w-00",
                "name": "",
                "path": "",
                "last_opened_at": null,
                "open_on_startup": false
            })
        );
        Ok(())
    }

    // 覆盖：完整工作区记录 JSON 往返一致。
    #[test]
    fn workspace_record_round_trips() -> anyhow::Result<()> {
        let json = r#"{
            "workspace_id": "w-0a",
            "name": "我的工作区",
            "path": "/abs/path",
            "last_opened_at": 1765584000123,
            "open_on_startup": true
        }"#;
        let record: WorkspaceRecord = serde_json::from_str(json)?;
        assert_eq!(record.name, "我的工作区");
        assert_eq!(record.path, "/abs/path");
        assert_eq!(record.last_opened_at, Some(1765584000123));
        assert!(record.open_on_startup);
        let reparsed: WorkspaceRecord = serde_json::from_str(&serde_json::to_string(&record)?)?;
        assert_eq!(reparsed, record);
        Ok(())
    }

    // 覆盖：缺少或非法的 workspace_id 直接反序列化失败。
    #[test]
    fn workspace_record_requires_workspace_id() {
        let result = serde_json::from_str::<WorkspaceRecord>("{\"name\":\"x\"}");
        assert!(result.is_err());
        let result = serde_json::from_str::<WorkspaceRecord>("{\"workspace_id\":\"bad\"}");
        assert!(result.is_err());
    }

    // 覆盖：空对象补齐完整工作区元数据默认值。
    #[test]
    fn workspace_meta_defaults_full_object() -> anyhow::Result<()> {
        let meta: WorkspaceMeta = serde_json::from_str("{}")?;
        assert_eq!(meta, WorkspaceMeta::default());
        assert_eq!(meta.theme_color, None);
        assert_eq!(meta.created_at, 0);
        assert!(!meta.dock_layout.detached);
        assert_eq!(meta.dock_layout.edge, DockEdge::Left);
        assert!(meta.preferences.clear_auth_on_update);
        assert_eq!(meta.main_window, None);
        Ok(())
    }

    // 覆盖：部分字段缺失时保留已有字段并补齐其余默认值。
    #[test]
    fn workspace_meta_keeps_present_fields_and_defaults_rest() -> anyhow::Result<()> {
        let json = r##"{
            "theme_color": "#4f8cff",
            "created_at": 1765584000123,
            "dock_layout": { "detached": true },
            "preferences": { "clear_auth_on_update": false },
            "main_window": { "w": 1024, "h": 720, "maximized": true }
        }"##;
        let meta: WorkspaceMeta = serde_json::from_str(json)?;
        assert_eq!(meta.theme_color.as_deref(), Some("#4f8cff"));
        assert_eq!(meta.created_at, 1765584000123);
        assert!(meta.dock_layout.detached);
        assert_eq!(meta.dock_layout.edge, DockEdge::Left);
        assert!(!meta.preferences.clear_auth_on_update);
        let main_window = meta.main_window;
        assert!(main_window.is_some());
        if let Some(window) = main_window {
            assert_eq!(window.x, 0.0);
            assert_eq!(window.y, 0.0);
            assert_eq!(window.w, 1024.0);
            assert_eq!(window.h, 720.0);
            assert!(window.maximized);
        }
        Ok(())
    }

    // 覆盖：完整工作区元数据 JSON 往返一致。
    #[test]
    fn workspace_meta_round_trips_through_json() -> anyhow::Result<()> {
        let meta = WorkspaceMeta {
            theme_color: Some("#4f8cff".to_string()),
            created_at: 1765584000123,
            dock_layout: DockLayout {
                detached: true,
                edge: DockEdge::Right,
            },
            preferences: WorkspacePreferences {
                clear_auth_on_update: false,
            },
            main_window: Some(MainWindowState {
                x: 10.0,
                y: 20.0,
                w: 1024.0,
                h: 720.0,
                maximized: false,
            }),
        };
        let reparsed: WorkspaceMeta = serde_json::from_str(&serde_json::to_string(&meta)?)?;
        assert_eq!(reparsed, meta);
        Ok(())
    }

    // 覆盖：停靠边缘序列化为小写文本，未知值反序列化失败。
    #[test]
    fn dock_edge_serializes_lowercase() -> anyhow::Result<()> {
        let cases = [
            (DockEdge::Left, "left"),
            (DockEdge::Right, "right"),
            (DockEdge::Top, "top"),
            (DockEdge::Bottom, "bottom"),
        ];
        for (edge, expected) in cases {
            assert_eq!(serde_json::to_string(&edge)?, format!("\"{expected}\""));
        }
        assert!(serde_json::from_str::<DockEdge>("\"middle\"").is_err());
        Ok(())
    }
}
