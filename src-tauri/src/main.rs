// Windows 下开发与发布构建都隐藏控制台窗口，避免双击可执行文件时跟着弹出命令行。
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    cogx_tauri::run()
}
