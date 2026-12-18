//! 宿主窗口层：统一创建与关闭控制中心、工作区主窗等宿主窗口。
//!
//! 窗口只在服务启动并拿到端口后创建，页面地址统一落在宿主域 `cogx.localhost`。

use cogx_core::contract::WorkspaceId;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindowBuilder;

/// 宿主窗口操作请求：由宿主 API 与启动流程发出，窗口层异步消费。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowRequest {
    /// 打开（或聚焦）指定工作区的主窗。
    OpenWorkspace {
        workspace_id: WorkspaceId,
        name: String,
    },
    /// 关闭指定工作区的主窗。
    CloseWorkspace { workspace_id: WorkspaceId },
}

/// 控制中心窗口标签。
pub const CONTROL_WINDOW_LABEL: &str = "control";

/// 控制中心页面地址。
pub fn control_url(port: u16) -> String {
    format!("http://cogx.localhost:{port}/control.html")
}

/// 工作区主窗标签：`workspace-<短ID>`，与实例记录的窗口标签保持一致。
pub fn workspace_label(workspace_id: &WorkspaceId) -> String {
    format!("workspace-{}", workspace_id.as_str())
}

/// 工作区主窗页面地址；工作区短 ID 显式放在查询串里。
pub fn workspace_url(port: u16, workspace_id: &WorkspaceId) -> String {
    format!(
        "http://cogx.localhost:{port}/workspace.html?workspace={}",
        workspace_id.as_str()
    )
}

// 创建或聚焦控制中心窗口。
pub fn ensure_control_window(app: &AppHandle, port: u16) -> anyhow::Result<()> {
    if let Some(window) = app.get_webview_window(CONTROL_WINDOW_LABEL) {
        let _ = window.set_focus();
        return Ok(());
    }
    build_window(
        app,
        CONTROL_WINDOW_LABEL,
        &control_url(port),
        "CogX 控制中心",
        1000.0,
        700.0,
    )
}

// 创建或聚焦工作区主窗；同短 ID 只保留一个主窗。
pub fn ensure_workspace_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    name: &str,
) -> anyhow::Result<()> {
    let label = workspace_label(workspace_id);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.set_focus();
        return Ok(());
    }
    let title = format!("CogX · {name} ({})", workspace_id.as_str());
    build_window(
        app,
        &label,
        &workspace_url(port, workspace_id),
        &title,
        1120.0,
        760.0,
    )
}

// 关闭工作区主窗；主窗关闭不等于结束工作区，实例仍由服务端状态托管。
pub fn close_workspace_window(app: &AppHandle, workspace_id: &WorkspaceId) {
    let label = workspace_label(workspace_id);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.close();
    }
}

// 按请求执行窗口操作；创建失败只记录终端错误，不中断服务。
pub fn handle_window_request(app: &AppHandle, port: u16, request: WindowRequest) {
    match request {
        WindowRequest::OpenWorkspace { workspace_id, name } => {
            if let Err(error) = ensure_workspace_window(app, port, &workspace_id, &name) {
                eprintln!("[cogx] failed to open workspace window: {error}");
            }
        }
        WindowRequest::CloseWorkspace { workspace_id } => {
            close_workspace_window(app, &workspace_id);
        }
    }
}

// 统一窗口配置：外链到本地服务，尺寸与标题由调用方指定。
fn build_window(
    app: &AppHandle,
    label: &str,
    url: &str,
    title: &str,
    width: f64,
    height: f64,
) -> anyhow::Result<()> {
    let parsed = url
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid window url {url}: {error}"))?;
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::External(parsed))
        .title(title)
        .inner_size(width, height)
        .browser_accelerator_keys(false)
        // 关闭 Tauri 系统拖放接管，页面内原生 HTML5 拖放（导入 zip/文件夹）才能在所有平台生效。
        .disable_drag_drop_handler()
        .build()?;
    let _ = window.set_focus();
    Ok(())
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::control_url;
    use super::workspace_label;
    use super::workspace_url;
    use cogx_core::contract::WorkspaceId;

    // 覆盖：控制中心与工作区主窗地址、标签符合约定。
    #[test]
    fn builds_host_window_urls_and_labels() -> anyhow::Result<()> {
        assert_eq!(
            control_url(51234),
            "http://cogx.localhost:51234/control.html"
        );
        let workspace_id = WorkspaceId::parse("w-00")?;
        assert_eq!(workspace_label(&workspace_id), "workspace-w-00");
        assert_eq!(
            workspace_url(51234, &workspace_id),
            "http://cogx.localhost:51234/workspace.html?workspace=w-00"
        );
        Ok(())
    }
}
