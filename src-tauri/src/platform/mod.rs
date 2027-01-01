//! 平台能力层：把系统差异收口在这里，业务层只调用平台无关的入口。
//!
//! 包含连续时钟、进程指标、开机自启、外部编辑器、目录与外链打开、原生提示、目录选择、路径解析与托盘点击策略。

pub mod autostart;
pub mod clipboard;
pub mod clock;
pub mod display;
pub mod editor;
pub mod launcher;
pub mod locale;
pub mod metrics;
pub mod opener;
pub mod paths;
pub mod picker;
pub mod process;
pub mod prompt;
pub mod proxy;
pub mod tray;
pub mod wallpaper;
pub mod window;

#[cfg(target_os = "macos")]
mod mac_app;
#[cfg(target_os = "windows")]
mod win_com;
#[cfg(target_os = "windows")]
mod win_registry;
