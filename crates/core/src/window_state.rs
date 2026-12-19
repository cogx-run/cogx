//! Solo/Weblet 窗口状态：位置尺寸与外观的落盘，以及出屏收回与尺寸约束的纯计算。
//!
//! 状态文件位于 `<工作区>/.cogx/state/<plugin_id>.json`，顶层是 `solo_window`，
//! 由宿主维护；文件内部不重复存 plugin_id。缺失或损坏按没有保存状态处理。

use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::PluginId;
use crate::contract::PluginState;
use crate::contract::SoloMeta;
use crate::contract::SoloWindowState;
use crate::error::CogxError;
use crate::file::write_json_atomic;
use crate::workspace::COGX_DIR_NAME;

/// Solo 窗口全局最小边长（逻辑像素）。
pub const SOLO_MIN_SIZE: f64 = 160.0;
/// Solo 窗口全局最大边长（逻辑像素）。
pub const SOLO_MAX_SIZE: f64 = 4096.0;

/// 显示器可用区域（逻辑像素），用于把越界窗口收回屏内。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorRect {
    /// 屏幕左上角横坐标。
    pub x: f64,
    /// 屏幕左上角纵坐标。
    pub y: f64,
    /// 可用宽度。
    pub width: f64,
    /// 可用高度。
    pub height: f64,
}

/// Solo 窗口尺寸约束：meta 的最小尺寸与全局 160–4096 的上下限。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoloSizeConstraints {
    /// 最小宽度。
    pub min_width: f64,
    /// 最小高度。
    pub min_height: f64,
    /// 最大宽度。
    pub max_width: f64,
    /// 最大高度。
    pub max_height: f64,
}

impl SoloSizeConstraints {
    /// 由插件 `meta.solo` 推导约束；min 被限制在全局允许范围内。
    pub fn from_meta(meta: &SoloMeta) -> Self {
        Self {
            min_width: (f64::from(meta.min_width)).clamp(SOLO_MIN_SIZE, SOLO_MAX_SIZE),
            min_height: (f64::from(meta.min_height)).clamp(SOLO_MIN_SIZE, SOLO_MAX_SIZE),
            max_width: SOLO_MAX_SIZE,
            max_height: SOLO_MAX_SIZE,
        }
    }
}

impl SoloWindowState {
    /// 首次打开：按 `meta.solo` 预设检查尺寸与默认外观，并居中放到主显示器（无显示器时落在原点）。
    pub fn initial(meta: &SoloMeta, monitors: &[MonitorRect]) -> Self {
        let constraints = SoloSizeConstraints::from_meta(meta);
        let width = clamp_size(
            f64::from(meta.width),
            constraints.min_width,
            constraints.max_width,
        );
        let height = clamp_size(
            f64::from(meta.height),
            constraints.min_height,
            constraints.max_height,
        );
        let mut state = Self {
            x: 0.0,
            y: 0.0,
            width,
            height,
            always_on_top: false,
            click_through: false,
            frame: meta.frame,
            opacity: 1.0,
            background_color: None,
        };
        if let Some(primary) = monitors.first() {
            state.x = primary.x + (primary.width - width) / 2.0;
            state.y = primary.y + (primary.height - height) / 2.0;
        }
        state
    }

    /// 规整尺寸并收回屏幕内：选与窗口交集面积最大的显示器，放不下时先收缩再夹紧坐标。
    ///
    /// 返回 `true` 表示状态发生了调整（调用方应把结果写回磁盘）。
    pub fn fit_to_monitors(
        &mut self,
        constraints: &SoloSizeConstraints,
        monitors: &[MonitorRect],
    ) -> bool {
        let original = self.clone();
        self.width = clamp_size(self.width, constraints.min_width, constraints.max_width);
        self.height = clamp_size(self.height, constraints.min_height, constraints.max_height);
        if !self.x.is_finite() {
            self.x = 0.0;
        }
        if !self.y.is_finite() {
            self.y = 0.0;
        }
        if monitors.is_empty() {
            return *self != original;
        }
        let mut chosen_index: usize = 0;
        let mut best_area: f64 = -1.0;
        for (index, monitor) in monitors.iter().enumerate() {
            let overlap_width =
                (self.x + self.width).min(monitor.x + monitor.width) - self.x.max(monitor.x);
            let overlap_height =
                (self.y + self.height).min(monitor.y + monitor.height) - self.y.max(monitor.y);
            let area = if overlap_width > 0.0 && overlap_height > 0.0 {
                overlap_width * overlap_height
            } else {
                0.0
            };
            if area > best_area {
                chosen_index = index;
                best_area = area;
            }
        }
        // 没有任何交集时回落到主显示器（第一个）收回。
        let monitor = if best_area > 0.0 {
            monitors[chosen_index]
        } else {
            monitors[0]
        };
        // 窗口比显示器大时收缩到显示器尺寸，保证后续坐标夹紧区间合法。
        self.width = self.width.min(monitor.width);
        self.height = self.height.min(monitor.height);
        let max_x = monitor.x + (monitor.width - self.width).max(0.0);
        let max_y = monitor.y + (monitor.height - self.height).max(0.0);
        self.x = self.x.clamp(monitor.x, max_x);
        self.y = self.y.clamp(monitor.y, max_y);
        *self != original
    }

    /// 规整从磁盘读入的外观字段：透明度夹到 0–1，颜色必须为 `#RRGGBB`。
    pub fn sanitize(&mut self) {
        if !self.opacity.is_finite() {
            self.opacity = 1.0;
        }
        self.opacity = self.opacity.clamp(0.0, 1.0);
        self.background_color = self
            .background_color
            .take()
            .map(|value| value.trim().to_ascii_uppercase())
            .filter(|value| is_hex_color(value));
    }
}

// 把任意数值尺寸夹到 [min, max]，非有限值回落到 min。
fn clamp_size(value: f64, min: f64, max: f64) -> f64 {
    if !value.is_finite() {
        return min;
    }
    value.clamp(min, max)
}

// 校验 `#RRGGBB` 格式的颜色字符串。
fn is_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' {
        return false;
    }
    bytes[1..].iter().all(|byte| byte.is_ascii_hexdigit())
}

/// 窗口状态文件路径：`<工作区>/.cogx/state/<plugin_id>.json`。
pub fn solo_state_path(workspace_root: &Path, plugin_id: &PluginId) -> PathBuf {
    workspace_root
        .join(COGX_DIR_NAME)
        .join("state")
        .join(format!("{}.json", plugin_id.as_str()))
}

/// 读取独立窗口状态；文件缺失、损坏或没有 `solo_window` 返回 None。
pub fn load_solo_state(workspace_root: &Path, plugin_id: &PluginId) -> Option<SoloWindowState> {
    let path = solo_state_path(workspace_root, plugin_id);
    let raw = fs::read_to_string(path).ok()?;
    let mut state = serde_json::from_str::<PluginState>(&raw)
        .ok()?
        .solo_window?;
    state.sanitize();
    Some(state)
}

/// 原子保存独立窗口状态到 `state/<plugin_id>.json` 的 `solo_window`。
pub fn save_solo_state(
    workspace_root: &Path,
    plugin_id: &PluginId,
    state: &SoloWindowState,
) -> anyhow::Result<()> {
    let dir = workspace_root.join(COGX_DIR_NAME).join("state");
    fs::create_dir_all(&dir).map_err(|error| {
        CogxError::internal(format!("failed to create state directory: {error}"))
    })?;
    let mut normalized = state.clone();
    normalized.sanitize();
    let wrapper = PluginState {
        solo_window: Some(normalized),
    };
    write_json_atomic(&solo_state_path(workspace_root, plugin_id), &wrapper)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
