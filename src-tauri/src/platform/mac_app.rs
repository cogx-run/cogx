//! macOS 平台公共支撑：用 NSWorkspace 打开应用与文档并等待系统回调。

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use block2::DynBlock;
use block2::RcBlock;
use cogx_core::CogxError;
use objc2::rc::Retained;
use objc2_app_kit::NSRunningApplication;
use objc2_app_kit::NSWorkspace;
use objc2_app_kit::NSWorkspaceOpenConfiguration;
use objc2_foundation::NSArray;
use objc2_foundation::NSError;
use objc2_foundation::NSString;
use objc2_foundation::NSURL;

/// 等待 NSWorkspace 启动回调的最长时间：回调由 LaunchServices 触发，正常在毫秒级返回。
const OPEN_TIMEOUT: Duration = Duration::from_secs(15);

/// 用 .app 打开文档并附带启动参数；启动失败返回 false。
///
/// Apple 文档：`openURLs:withApplicationAtURL:configuration:completionHandler:` 与
/// `openApplicationAtURL:configuration:completionHandler:` 是 macOS 10.15+ 推荐的启动方式。
pub(crate) fn open_application(
    application: &Path,
    documents: &[&Path],
    arguments: &[String],
) -> anyhow::Result<bool> {
    let workspace = NSWorkspace::sharedWorkspace();
    let application_url = file_url(application);
    open_with_workspace(&workspace, &application_url, documents, arguments)
}

/// 按 bundle 标识打开文档到指定应用；未安装该应用返回 None，启动失败返回 Some(false)。
pub(crate) fn open_documents_with_bundle(
    bundle_id: &str,
    documents: &[&Path],
) -> anyhow::Result<Option<bool>> {
    let workspace = NSWorkspace::sharedWorkspace();
    let identifier = NSString::from_str(bundle_id);
    let Some(application_url) = workspace.URLForApplicationWithBundleIdentifier(&identifier) else {
        return Ok(None);
    };
    let result = open_with_workspace(&workspace, &application_url, documents, &[])?;
    Ok(Some(result))
}

// 构造 NSWorkspaceOpenConfiguration 并调用对应的启动方法，阻塞等待一次性完成回调。
fn open_with_workspace(
    workspace: &NSWorkspace,
    application_url: &NSURL,
    documents: &[&Path],
    arguments: &[String],
) -> anyhow::Result<bool> {
    let configuration = NSWorkspaceOpenConfiguration::new();
    if !arguments.is_empty() {
        let argument_objects = string_array(arguments);
        let mut argument_refs: Vec<&NSString> = Vec::new();
        for item in &argument_objects {
            argument_refs.push(&**item);
        }
        configuration.setArguments(&NSArray::from_slice(&argument_refs));
    }
    let (sender, receiver) = mpsc::channel::<bool>();
    let completion = RcBlock::new(
        move |_app: *mut NSRunningApplication, error: *mut NSError| {
            let _ = sender.send(error.is_null());
        },
    );
    let completion_block: &DynBlock<dyn Fn(*mut NSRunningApplication, *mut NSError)> = &completion;
    if documents.is_empty() {
        workspace.openApplicationAtURL_configuration_completionHandler(
            application_url,
            &configuration,
            Some(completion_block),
        );
    } else {
        let url_objects = url_array(documents);
        let mut url_refs: Vec<&NSURL> = Vec::new();
        for item in &url_objects {
            url_refs.push(&**item);
        }
        workspace.openURLs_withApplicationAtURL_configuration_completionHandler(
            &NSArray::from_slice(&url_refs),
            application_url,
            &configuration,
            Some(completion_block),
        );
    }
    match receiver.recv_timeout(OPEN_TIMEOUT) {
        Ok(success) => Ok(success),
        Err(_) => {
            Err(CogxError::internal("timed out waiting for NSWorkspace open callback").into())
        }
    }
}

// 把 Rust 字符串列表转成 NSString 对象数组，供 NSWorkspaceOpenConfiguration 设置启动参数。
fn string_array(values: &[String]) -> Vec<Retained<NSString>> {
    let mut output: Vec<Retained<NSString>> = Vec::new();
    for value in values {
        output.push(NSString::from_str(value));
    }
    output
}

// 把路径列表转成 file URL 对象数组，保持对象所有权以支撑底层 NSArray 的借用。
fn url_array(paths: &[&Path]) -> Vec<Retained<NSURL>> {
    let mut output: Vec<Retained<NSURL>> = Vec::new();
    for path in paths {
        output.push(file_url(path));
    }
    output
}

// 把文件系统路径转成 NSURL file URL。
fn file_url(path: &Path) -> Retained<NSURL> {
    let text = path.to_string_lossy();
    NSURL::fileURLWithPath(&NSString::from_str(&text))
}
