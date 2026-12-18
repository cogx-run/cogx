//! Solo 窗口状态：位置尺寸与置顶/穿透标记的落盘，以及出屏收回与尺寸约束的纯计算。
//!
//! 状态文件位于 `<工作区>/.cogx/state/<plugin_id>.json`，由宿主维护；文件内不重复存 plugin_id。

use std::fs;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::contract::PluginId;
use crate::contract::SoloMeta;
use crate::error::CogxError;
use crate::file::write_json_atomic;
use crate::workspace::COGX_DIR_NAME;

/// Solo 窗口全局最小边长（逻辑像素）。
pub const SOLO_MIN_SIZE: f64 = 160.0;
/// Solo 窗口全局最大边长（逻辑像素）。
pub const SOLO_MAX_SIZE: f64 = 4096.0;
/// `meta.solo` 未给出时默认尺寸。
const DEFAULT_SOLO_WIDTH: f64 = 360.0;
const DEFAULT_SOLO_HEIGHT: f64 = 480.0;

/// 单个 Solo 插件窗口保存的运行时状态。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
    /// 是否鼠标穿透。
    pub click_through: bool,
}

impl Default for SoloWindowState {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: DEFAULT_SOLO_WIDTH,
            height: DEFAULT_SOLO_HEIGHT,
            always_on_top: false,
            click_through: false,
        }
    }
}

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
    /// 首次打开：按 `meta.solo` 预设检查尺寸，并居中放到主显示器（无显示器时落在原点）。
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
}

// 把任意数值尺寸夹到 [min, max]，非有限值回落到 min。
fn clamp_size(value: f64, min: f64, max: f64) -> f64 {
    if !value.is_finite() {
        return min;
    }
    value.clamp(min, max)
}

/// Solo 窗口状态文件路径：`<工作区>/.cogx/state/<plugin_id>.json`。
pub fn solo_state_path(workspace_root: &Path, plugin_id: &PluginId) -> PathBuf {
    workspace_root
        .join(COGX_DIR_NAME)
        .join("state")
        .join(format!("{}.json", plugin_id.as_str()))
}

/// 读取 Solo 窗口状态；文件缺失或损坏返回 None，由调用方按 `meta.solo` 初始化。
pub fn load_solo_state(workspace_root: &Path, plugin_id: &PluginId) -> Option<SoloWindowState> {
    let path = solo_state_path(workspace_root, plugin_id);
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<SoloWindowState>(&raw).ok()
}

/// 原子保存 Solo 窗口状态到 `.cogx/state/<plugin_id>.json`。
pub fn save_solo_state(
    workspace_root: &Path,
    plugin_id: &PluginId,
    state: &SoloWindowState,
) -> anyhow::Result<()> {
    let dir = workspace_root.join(COGX_DIR_NAME).join("state");
    fs::create_dir_all(&dir).map_err(|error| {
        CogxError::internal(format!("failed to create state directory: {error}"))
    })?;
    write_json_atomic(&solo_state_path(workspace_root, plugin_id), state)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
