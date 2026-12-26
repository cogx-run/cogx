// Solo 窗口状态单元测试：覆盖初始布局、出屏收回、尺寸约束、磁盘读写与损坏回退。

use super::MonitorRect;
use crate::contract::SoloMeta;

mod appearance;
mod geometry;

// 构造测试用 meta：默认 360x480、min 200x200、显示系统标题栏、不透明。
fn sample_meta(width: u32, height: u32, min_width: u32, min_height: u32) -> SoloMeta {
    SoloMeta {
        width,
        height,
        min_width,
        min_height,
        titlebar: true,
        resizable: true,
        transparent: false,
    }
}

// 构造主显示器：0,0 起 1920x1080。
fn primary_monitor() -> MonitorRect {
    MonitorRect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    }
}
