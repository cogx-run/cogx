//! 平台能力层：把系统差异收口在这里，业务层只调用平台无关的入口。
//!
//! 包含连续时钟、进程指标、开机自启、外部编辑器、目录与外链打开、原生提示与目录选择。

pub mod autostart;
pub mod clock;
pub mod editor;
pub mod metrics;
pub mod opener;
pub mod picker;
pub mod prompt;
