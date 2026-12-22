//! 平台能力：系统原生目录选择器。业务层只拿到选中路径，不接触平台对话框实现。

use cogx_core::CogxError;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

/// 调用系统原生文件夹选择器，返回用户选中的目录绝对路径；取消返回 None。
pub async fn pick_directory(
    app: &AppHandle,
    title: Option<&str>,
) -> anyhow::Result<Option<String>> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let mut builder = app.dialog().file();
    if let Some(title) = title {
        let trimmed = title.trim();
        if !trimmed.is_empty() {
            builder = builder.set_title(trimmed);
        }
    }
    builder.pick_folder(move |folder| {
        let selected = folder
            .and_then(|item| item.into_path().ok())
            .map(|path| path.to_string_lossy().to_string());
        let _ = sender.send(selected);
    });
    receiver
        .await
        .map_err(|_| CogxError::internal("directory picker did not return a selection").into())
}
