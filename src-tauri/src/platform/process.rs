//! 平台能力：外部命令窗口策略。
//!
//! Windows 上后台调用命令行工具时统一隐藏控制台窗口，避免启动或关闭插件、读取内存指标等操作闪现黑框；
//! 其它平台无需处理。

use std::process::Command;

/// Windows 创建进程时不显示控制台窗口的创建标志。
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 让外部命令静默运行：Windows 隐藏控制台窗口，其它平台保持默认行为。
pub fn hide_console_window(command: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = command;
    }
}
