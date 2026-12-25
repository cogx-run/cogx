//! 平台能力：系统原生目录与文件选择器。业务层只拿到选中路径，不接触平台对话框实现。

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

/// 调用系统原生文件选择器，返回用户选中的文件绝对路径列表；取消返回空列表。
///
/// `extensions` 为扩展名过滤（例如 `zip`、`html`），空列表表示不限制类型。
pub async fn pick_files(
    app: &AppHandle,
    title: Option<&str>,
    extensions: Option<&[String]>,
) -> anyhow::Result<Vec<String>> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let mut builder = app.dialog().file();
    if let Some(title) = title {
        let trimmed = title.trim();
        if !trimmed.is_empty() {
            builder = builder.set_title(trimmed);
        }
    }
    if let Some(extensions) = extensions {
        let mut valid: Vec<&str> = Vec::new();
        for extension in extensions {
            let cleaned = extension.trim().trim_start_matches('.');
            if cleaned.is_empty() {
                continue;
            }
            if cleaned.contains(['/', '\\', '*', '?']) {
                continue;
            }
            valid.push(cleaned);
        }
        if !valid.is_empty() {
            builder = builder.add_filter("Files", &valid);
        }
    }
    builder.pick_files(move |files| {
        let selected: Vec<String> = files
            .unwrap_or_default()
            .into_iter()
            .filter_map(|item| item.into_path().ok())
            .map(|path| path.to_string_lossy().to_string())
            .collect();
        let _ = sender.send(selected);
    });
    receiver
        .await
        .map_err(|_| CogxError::internal("file picker did not return a selection").into())
}
