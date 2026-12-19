use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 插件宿主状态：当前只记录 Solo/Weblet 独立窗口状态。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct PluginState {
    /// 独立窗口状态；从未打开过或没有保存状态时为空。
    pub solo_window: Option<SoloWindowState>,
}

/// Solo/Weblet 独立窗口的持久化状态：位置、尺寸与外观。
///
/// Weblet 与一般插件使用同一结构，只是固定系统标题栏边框、忽略 `frame` 字段。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct SoloWindowState {
    /// 窗口左上角横坐标（逻辑像素）。
    pub x: f64,
    /// 窗口左上角纵坐标（逻辑像素）。
    pub y: f64,
    /// 窗口宽度（逻辑像素）。
    pub width: f64,
    /// 窗口高度（逻辑像素）。
    pub height: f64,
    /// 是否置顶。
    pub always_on_top: bool,
    /// 是否开启鼠标穿透。
    pub click_through: bool,
    /// 是否保留系统边框；`false` 表示无边框挂件。
    pub frame: bool,
    /// 背景不透明度（0–1）。
    pub opacity: f64,
    /// 背景颜色（`#RRGGBB`）；为空时使用默认背景。
    pub background_color: Option<String>,
}

/// 首次打开尚无保存状态时的窗口默认值。
impl Default for SoloWindowState {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 360.0,
            height: 480.0,
            always_on_top: false,
            click_through: false,
            frame: false,
            opacity: 1.0,
            background_color: None,
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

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
            assert_eq!(window.width, 360.0);
            assert_eq!(window.height, 480.0);
            assert!(!window.always_on_top);
            assert!(!window.click_through);
            assert!(!window.frame);
            assert_eq!(window.opacity, 1.0);
            assert_eq!(window.background_color, None);
        }
        Ok(())
    }

    // 覆盖：已有 solo_window 字段完整保留并 JSON 往返一致。
    #[test]
    fn plugin_state_keeps_present_fields() -> anyhow::Result<()> {
        let json = r##"{
            "solo_window": {
                "x": 120.0,
                "y": 80.0,
                "width": 400.0,
                "height": 520.0,
                "always_on_top": true,
                "click_through": true,
                "frame": true,
                "opacity": 0.85,
                "background_color": "#112233"
            }
        }"##;
        let state: PluginState = serde_json::from_str(json)?;
        assert!(state.solo_window.is_some());
        if let Some(window) = &state.solo_window {
            assert_eq!(window.x, 120.0);
            assert_eq!(window.y, 80.0);
            assert_eq!(window.width, 400.0);
            assert_eq!(window.height, 520.0);
            assert!(window.always_on_top);
            assert!(window.click_through);
            assert!(window.frame);
            assert_eq!(window.opacity, 0.85);
            assert_eq!(window.background_color.as_deref(), Some("#112233"));
        }
        let reparsed: PluginState = serde_json::from_str(&serde_json::to_string(&state)?)?;
        assert_eq!(reparsed, state);
        Ok(())
    }
}
