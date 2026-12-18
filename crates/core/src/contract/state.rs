use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Solo 窗口持久化状态：位置、尺寸与置顶/透明度/穿透选项。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct SoloWindowState {
    /// 窗口左上角横坐标；为空表示由宿主自动摆位。
    pub x: Option<f64>,
    /// 窗口左上角纵坐标；为空表示由宿主自动摆位。
    pub y: Option<f64>,
    /// 窗口宽度（逻辑像素）。
    pub w: f64,
    /// 窗口高度（逻辑像素）。
    pub h: f64,
    /// 是否置顶。
    pub always_on_top: bool,
    /// 背景不透明度（0–1）。
    pub opacity: f64,
    /// 是否开启鼠标穿透。
    pub click_through: bool,
}

/// 窗口首次启动的默认值；x/y 为 null 表示由宿主自动摆位。
impl Default for SoloWindowState {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            w: 360.0,
            h: 480.0,
            always_on_top: false,
            opacity: 1.0,
            click_through: false,
        }
    }
}

/// 插件持久化状态，当前只记录 Solo 窗口位置与外观。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct PluginState {
    /// Solo 窗口状态；从未打开过 Solo 时为空。
    pub solo_window: Option<SoloWindowState>,
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::PluginState;
    use super::SoloWindowState;

    // 覆盖：缺省插件状态没有 Solo 窗口，序列化为 null。
    #[test]
    fn plugin_state_defaults_to_no_solo_window() -> anyhow::Result<()> {
        let state: PluginState = serde_json::from_str("{}")?;
        assert_eq!(state, PluginState::default());
        assert_eq!(state.solo_window, None);
        let value = serde_json::to_value(&state)?;
        assert_eq!(value, serde_json::json!({ "solo_window": null }));
        Ok(())
    }

    // 覆盖：空的 solo_window 对象补齐默认尺寸与外观字段。
    #[test]
    fn solo_window_defaults_match_contract() -> anyhow::Result<()> {
        let state: PluginState = serde_json::from_str("{\"solo_window\":{}}")?;
        let window = state.solo_window;
        assert!(window.is_some());
        if let Some(window) = window {
            assert_eq!(window, SoloWindowState::default());
            assert_eq!(window.x, None);
            assert_eq!(window.y, None);
            assert_eq!(window.w, 360.0);
            assert_eq!(window.h, 480.0);
            assert!(!window.always_on_top);
            assert_eq!(window.opacity, 1.0);
            assert!(!window.click_through);
        }
        Ok(())
    }

    // 覆盖：已有 Solo 窗口字段完整保留并 JSON 往返一致。
    #[test]
    fn plugin_state_keeps_present_fields() -> anyhow::Result<()> {
        let json = r#"{
            "solo_window": {
                "x": 120.0,
                "y": 80.0,
                "w": 400.0,
                "h": 520.0,
                "always_on_top": true,
                "opacity": 0.85,
                "click_through": true
            }
        }"#;
        let state: PluginState = serde_json::from_str(json)?;
        assert!(state.solo_window.is_some());
        if let Some(window) = &state.solo_window {
            assert_eq!(window.x, Some(120.0));
            assert_eq!(window.y, Some(80.0));
            assert_eq!(window.w, 400.0);
            assert_eq!(window.h, 520.0);
            assert!(window.always_on_top);
            assert_eq!(window.opacity, 0.85);
            assert!(window.click_through);
        }
        let reparsed: PluginState = serde_json::from_str(&serde_json::to_string(&state)?)?;
        assert_eq!(reparsed, state);
        Ok(())
    }
}
