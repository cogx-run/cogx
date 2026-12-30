// 批次 9 控制中心集成测试：启动偏好、数据/残留/缓存管理、日志导出清理与通知确认窗口。

#[path = "../common/mod.rs"]
mod common;

use anyhow::Context;

use cogx_tauri::window::WindowRequest;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

mod data;
mod detail;
mod launcher;
mod logs;
mod notify;
mod startup;

// 读取下一条窗口请求，超时 2 秒。
async fn recv_window_request(
    receiver: &mut UnboundedReceiver<WindowRequest>,
) -> anyhow::Result<WindowRequest> {
    let next = tokio::time::timeout(Duration::from_secs(2), receiver.recv())
        .await
        .context("timed out waiting for window request")?;
    next.context("window request channel closed")
}

// 清空启动阶段排入队列的窗口请求。
fn drain_window_requests(receiver: &mut UnboundedReceiver<WindowRequest>) {
    while receiver.try_recv().is_ok() {}
}

// 向指定 JSONL 文件追加一条 JSON 记录（自动创建父目录）。
fn append_jsonl(path: &Path, record: Value) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut text = fs::read_to_string(path).unwrap_or_default();
    text.push_str(&serde_json::to_string(&record)?);
    text.push('\n');
    fs::write(path, text)?;
    Ok(())
}
