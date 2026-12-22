//! Solo/Weblet 窗口状态：位置尺寸与外观的落盘，以及出屏收回与尺寸约束的纯计算。
//!
//! 状态文件位于 `<工作区>/.cogx/state/<plugin_id>.json`，顶层是 `solo_window`，
//! 由宿主维护；文件内部不重复存 plugin_id。缺失或损坏按没有保存状态处理。

use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::MainWindowState;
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
/// 工作区主窗最小宽度（逻辑像素）。
pub const MAIN_WINDOW_MIN_WIDTH: f64 = 640.0;
/// 工作区主窗最小高度（逻辑像素）。
pub const MAIN_WINDOW_MIN_HEIGHT: f64 = 480.0;
/// 工作区主窗最大边长（逻辑像素）。
pub const MAIN_WINDOW_MAX_SIZE: f64 = 4096.0;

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

/// Solo/Weblet 独立窗口外观局部更新：只覆盖出现的字段。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SoloAppearancePatch {
    /// 是否置顶；None 表示不修改。
    pub always_on_top: Option<bool>,
    /// 是否鼠标穿透；None 表示不修改。
    pub click_through: Option<bool>,
    /// 是否保留系统边框；Weblet 固定为 true 并忽略该字段。
    pub frame: Option<bool>,
    /// 背景不透明度（0.1–1.0）；None 表示不修改。
    pub opacity: Option<f64>,
    /// 背景颜色；外层 None 表示不修改，内层 None 表示清空为默认背景。
    pub background_color: Option<Option<String>>,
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
        fit_rect_to_monitors(
            &mut self.x,
            &mut self.y,
            &mut self.width,
            &mut self.height,
            FitLimits {
                min_width: constraints.min_width,
                min_height: constraints.min_height,
                max_width: constraints.max_width,
                max_height: constraints.max_height,
            },
            monitors,
        );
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

    /// 应用外观局部更新：先校验再写入；透明度限 0.1–1.0，背景色限 `#RRGGBB`。
    ///
    /// Weblet 固定系统边框，忽略 `frame` 修改，始终把 `frame` 保持为 true。
    pub fn apply_appearance(
        &mut self,
        patch: &SoloAppearancePatch,
        is_weblet: bool,
    ) -> anyhow::Result<()> {
        let opacity = match patch.opacity {
            Some(value) => {
                if !value.is_finite() || !(0.1..=1.0).contains(&value) {
                    return Err(
                        CogxError::invalid_argument("opacity must be between 0.1 and 1.0").into(),
                    );
                }
                Some(value)
            }
            None => None,
        };
        let background_color = match &patch.background_color {
            None => None,
            Some(None) => Some(None),
            Some(Some(raw)) => {
                let normalized = raw.trim().to_ascii_uppercase();
                if !is_hex_color(&normalized) {
                    return Err(CogxError::invalid_argument(
                        "background_color must be in #RRGGBB format",
                    )
                    .into());
                }
                Some(Some(normalized))
            }
        };
        if let Some(value) = patch.always_on_top {
            self.always_on_top = value;
        }
        if let Some(value) = patch.click_through {
            self.click_through = value;
        }
        if let Some(value) = opacity {
            self.opacity = value;
        }
        if let Some(value) = background_color {
            self.background_color = value;
        }
        if is_weblet {
            self.frame = true;
        } else if let Some(value) = patch.frame {
            self.frame = value;
        }
        Ok(())
    }

    /// 把窗口拉到指定显示器中央；窗口比显示器大时先收缩到显示器尺寸。
    ///
    /// 返回 `true` 表示位置或尺寸发生了变化；显示器区域非法时保持不变返回 false。
    pub fn center_on(&mut self, monitor: &MonitorRect) -> bool {
        if !monitor.width.is_finite()
            || !monitor.height.is_finite()
            || monitor.width <= 0.0
            || monitor.height <= 0.0
        {
            return false;
        }
        let original = self.clone();
        self.width = self.width.min(monitor.width);
        self.height = self.height.min(monitor.height);
        self.x = monitor.x + (monitor.width - self.width) / 2.0;
        self.y = monitor.y + (monitor.height - self.height) / 2.0;
        *self != original
    }
}

impl MainWindowState {
    /// 规整主窗尺寸并收回屏幕内：选交集面积最大的显示器，放不下时先收缩再夹紧坐标。
    ///
    /// 返回 `true` 表示状态发生了调整（调用方可写回磁盘）。
    pub fn fit_to_monitors(&mut self, monitors: &[MonitorRect]) -> bool {
        let original = *self;
        fit_rect_to_monitors(
            &mut self.x,
            &mut self.y,
            &mut self.w,
            &mut self.h,
            FitLimits {
                min_width: MAIN_WINDOW_MIN_WIDTH,
                min_height: MAIN_WINDOW_MIN_HEIGHT,
                max_width: MAIN_WINDOW_MAX_SIZE,
                max_height: MAIN_WINDOW_MAX_SIZE,
            },
            monitors,
        );
        *self != original
    }
}

// 矩形允许的尺寸上下限（逻辑像素）。
struct FitLimits {
    min_width: f64,
    min_height: f64,
    max_width: f64,
    max_height: f64,
}

// 把矩形夹到允许尺寸并收回有交集的显示器；无显示器时只规整尺寸与坐标非法值。
fn fit_rect_to_monitors(
    x: &mut f64,
    y: &mut f64,
    width: &mut f64,
    height: &mut f64,
    limits: FitLimits,
    monitors: &[MonitorRect],
) {
    *width = clamp_size(*width, limits.min_width, limits.max_width);
    *height = clamp_size(*height, limits.min_height, limits.max_height);
    if !x.is_finite() {
        *x = 0.0;
    }
    if !y.is_finite() {
        *y = 0.0;
    }
    if monitors.is_empty() {
        return;
    }
    let mut chosen_index: usize = 0;
    let mut best_area: f64 = -1.0;
    for (index, monitor) in monitors.iter().enumerate() {
        let overlap_width = (*x + *width).min(monitor.x + monitor.width) - (*x).max(monitor.x);
        let overlap_height = (*y + *height).min(monitor.y + monitor.height) - (*y).max(monitor.y);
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
    *width = (*width).min(monitor.width);
    *height = (*height).min(monitor.height);
    let max_x = monitor.x + (monitor.width - *width).max(0.0);
    let max_y = monitor.y + (monitor.height - *height).max(0.0);
    *x = (*x).clamp(monitor.x, max_x);
    *y = (*y).clamp(monitor.y, max_y);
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

/// 窗口背景 RGBA：只由窗口背景色与透明度计算，不触碰插件页面内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowBackground {
    /// 红色通道（0–255）。
    pub red: u8,
    /// 绿色通道（0–255）。
    pub green: u8,
    /// 蓝色通道（0–255）。
    pub blue: u8,
    /// 透明度通道（0–255）。
    pub alpha: u8,
}

/// 计算原生窗口背景色：显式颜色优先；否则非透明插件用白底、透明插件保持全透明。
///
/// `opacity` 只作为窗口背景颜色的 alpha（0–1），不会作用于插件页面本身。
pub fn resolve_window_background(
    opacity: f64,
    background_color: Option<&str>,
    transparent_default: bool,
) -> WindowBackground {
    let parsed = background_color.and_then(parse_hex_color);
    let (red, green, blue, has_background) = match parsed {
        Some((red, green, blue)) => (red, green, blue, true),
        None if transparent_default => (0, 0, 0, false),
        None => (255, 255, 255, true),
    };
    let alpha = if has_background {
        let clamped = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        (clamped * 255.0).round() as u8
    } else {
        0
    };
    WindowBackground {
        red,
        green,
        blue,
        alpha,
    }
}

/// 解析 `#RRGGBB` 格式的颜色字符串为 RGB 分量；格式非法返回 None。
pub fn parse_hex_color(value: &str) -> Option<(u8, u8, u8)> {
    let normalized = value.trim();
    if !is_hex_color(normalized) {
        return None;
    }
    let red = u8::from_str_radix(&normalized[1..3], 16).ok()?;
    let green = u8::from_str_radix(&normalized[3..5], 16).ok()?;
    let blue = u8::from_str_radix(&normalized[5..7], 16).ok()?;
    Some((red, green, blue))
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
