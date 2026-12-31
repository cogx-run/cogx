//! AI 助手文档 API：读取 `assets/doc` 下四份内置文档，合并运行时工作区路径与系统信息后写入剪贴板。

use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::HelperCopyResult;
use cogx_core::contract::HelperDocView;
use cogx_core::contract::HelperDocsResult;
use cogx_core::contract::HelperDownloadResult;
use cogx_core::contract::UiLanguage;
use cogx_core::contract::WorkspaceView;
use serde_json::Value;

use super::result_value;
use crate::state::ServerState;

/// 内置文档文件名与固定拼接顺序：提示词在最前，其后是产品与插件/主题规范。
const DOC_FILES: [&str; 4] = ["helper.md", "cogx.md", "plugin-api.md", "theme.md"];
/// 随包插件类型声明的文件名；下载到系统下载目录时沿用同名。
const TYPES_DECLARATION_FILE: &str = "cogx.d.ts";

// 读取四份内置文档原文；缺失时直接报内部错误，不静默跳过。
fn read_docs(state: &Arc<ServerState>) -> anyhow::Result<Vec<HelperDocView>> {
    let mut docs: Vec<HelperDocView> = Vec::new();
    for file_name in DOC_FILES {
        let path = state.docs_root.join(file_name);
        let content = cogx_fs::read_to_string(&path).map_err(|error| {
            CogxError::internal(format!(
                "failed to read helper doc {}: {error}",
                path.display()
            ))
        })?;
        docs.push(HelperDocView {
            file_name: file_name.to_string(),
            content,
        });
    }
    Ok(docs)
}

/// 读取四份内置文档原文，供 AI 助手页面做只读 Markdown 预览。
pub(super) async fn handle_helper_docs(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let docs = read_docs(state)?;
    result_value(HelperDocsResult { docs })
}

/// 合并四份文档并复制到系统剪贴板；helper.md 正文后追加当前运行环境与工作区路径。
pub(super) async fn handle_helper_copy(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let docs = read_docs(state)?;
    // 一次 Core 调用同时取工作区清单与当前语言，避免两次排队往返。
    let (workspaces, language) = state
        .core
        .call(|core| -> anyhow::Result<(Vec<WorkspaceView>, UiLanguage)> {
            let workspaces = core.list_workspaces()?;
            let language = core.current_language().unwrap_or_default();
            Ok((workspaces, language))
        })
        .await??;
    let workspace_lines: Vec<(String, String)> = workspaces
        .into_iter()
        .map(|workspace| (workspace.name, workspace.path))
        .collect();
    let prompt = build_helper_prompt(&docs, &workspace_lines, os_label(), language.as_str());
    let chars = prompt.chars().count();
    crate::platform::clipboard::write_clipboard(&prompt)?;
    let detail = format!("docs={} chars={chars}", docs.len());
    state.logger().log_system(
        "info",
        None,
        None,
        "helper.prompt",
        "COPIED",
        Some(detail.as_str()),
    );
    result_value(HelperCopyResult {
        chars,
        doc_count: docs.len(),
    })
}

// 类型声明与注入脚本同属随包 plugin-api 资源，目录相对 AI 助手文档目录的上级定位。
fn types_declaration_source(state: &Arc<ServerState>) -> anyhow::Result<PathBuf> {
    let assets_root = state
        .docs_root
        .parent()
        .ok_or_else(|| CogxError::internal("built-in assets root is unavailable"))?;
    Ok(assets_root.join("plugin-api").join(TYPES_DECLARATION_FILE))
}

/// 把声明字节写入指定目录下的 `cogx.d.ts`：目录不存在时自动创建，同名文件直接覆盖。
///
/// 抽成纯函数便于单测；写入走文件层，返回最终路径与字节数。
fn save_declaration(declaration: &[u8], directory: &Path) -> anyhow::Result<(PathBuf, u64)> {
    cogx_fs::create_dir_all(directory).map_err(|error| {
        CogxError::internal(format!(
            "failed to create downloads directory {}: {error}",
            directory.display()
        ))
    })?;
    let target = directory.join(TYPES_DECLARATION_FILE);
    cogx_fs::write(&target, declaration).map_err(|error| {
        CogxError::internal(format!("failed to write {}: {error}", target.display()))
    })?;
    Ok((target, declaration.len() as u64))
}

/// 下载插件类型声明：把随包 `cogx.d.ts` 写入系统下载目录（同名覆盖），返回保存路径与字节数。
pub(super) async fn handle_helper_download_types(
    state: &Arc<ServerState>,
) -> anyhow::Result<Value> {
    let source = types_declaration_source(state)?;
    let declaration = cogx_fs::read(&source).map_err(|error| {
        CogxError::internal(format!(
            "failed to read types declaration {}: {error}",
            source.display()
        ))
    })?;
    let downloads = crate::platform::paths::downloads_directory();
    let (target, bytes) = save_declaration(&declaration, &downloads)?;
    let path = target.to_string_lossy().into_owned();
    let detail = format!("bytes={bytes} file={path}");
    state.logger().log_system(
        "info",
        None,
        None,
        "helper.download_types",
        "SAVED",
        Some(detail.as_str()),
    );
    result_value(HelperDownloadResult { path, bytes })
}

// 运行环境操作系统名称：用用户可读的常见写法。
fn os_label() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    }
}

/// 拼出最终复制到剪贴板的提示词：四份文档按各自文件名一级标题顺序拼接。
///
/// helper.md 之后插入由宿主动态生成的「当前运行环境」与「当前工作区路径」，其余文档原样拼接。
pub(crate) fn build_helper_prompt(
    docs: &[HelperDocView],
    workspaces: &[(String, String)],
    os: &str,
    language: &str,
) -> String {
    let mut output = String::new();
    for (index, doc) in docs.iter().enumerate() {
        if index > 0 {
            output.push_str("\n\n");
        }
        output.push_str(doc.content.trim());
        if doc.file_name == "helper.md" {
            output.push_str("\n\n## 当前运行环境\n\n");
            output.push_str(&format!("- 操作系统：{os}\n- 界面语言：{language}\n"));
            output.push_str("\n## 当前工作区路径\n\n");
            if workspaces.is_empty() {
                output.push_str("（暂无已登记工作区）");
            } else {
                for (workspace_index, (name, path)) in workspaces.iter().enumerate() {
                    if workspace_index > 0 {
                        output.push('\n');
                    }
                    output.push_str(&format!("- {name}：{path}"));
                }
            }
        }
    }
    if !output.ends_with('\n') {
        output.push('\n');
    }
    output
}

#[cfg(test)]
mod tests {
    use super::build_helper_prompt;
    use super::save_declaration;
    use cogx_core::contract::HelperDocView;
    use std::fs;
    use std::path::PathBuf;
    use std::time::SystemTime;
    use std::time::UNIX_EPOCH;

    // 构造独立临时下载目录，避免并行测试互相遇到同名文件。
    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("cogx-helper-{name}-{}-{nanos}", std::process::id()))
    }

    // 覆盖：合并结果按文件名一级标题拼接，helper.md 后紧跟动态工作区路径与运行环境。
    #[test]
    fn builds_merged_prompt_with_workspace_context() {
        let docs = vec![
            HelperDocView {
                file_name: "helper.md".to_string(),
                content: "# helper.md\n\n你是 CogX 助手。\n".to_string(),
            },
            HelperDocView {
                file_name: "cogx.md".to_string(),
                content: "# cogx.md\n\nCogX 介绍。\n".to_string(),
            },
        ];
        let workspaces = vec![
            ("工作区甲".to_string(), "D:/notes".to_string()),
            ("工作区乙".to_string(), "E:/code".to_string()),
        ];
        let prompt = build_helper_prompt(&docs, &workspaces, "Windows", "zh-cn");
        let helper_pos = prompt.find("# helper.md").expect("helper title");
        let env_pos = prompt.find("## 当前运行环境").expect("env block");
        let ws_pos = prompt.find("## 当前工作区路径").expect("workspace block");
        let cogx_pos = prompt.find("# cogx.md").expect("cogx title");
        assert!(helper_pos < env_pos && env_pos < ws_pos && ws_pos < cogx_pos);
        assert!(prompt.contains("- 操作系统：Windows"));
        assert!(prompt.contains("- 工作区甲：D:/notes"));
        assert!(prompt.contains("- 工作区乙：E:/code"));
        assert!(prompt.ends_with('\n'));
    }

    // 覆盖：没有已登记工作区时明确写出占位说明，避免 AI 编造路径。
    #[test]
    fn builds_prompt_without_workspaces() {
        let docs = vec![HelperDocView {
            file_name: "helper.md".to_string(),
            content: "# helper.md\n".to_string(),
        }];
        let prompt = build_helper_prompt(&docs, &[], "macOS", "en");
        assert!(prompt.contains("（暂无已登记工作区）"));
        assert!(prompt.contains("- 操作系统：macOS"));
        assert!(prompt.contains("- 界面语言：en"));
    }

    // 覆盖：下载目录不存在时自动创建，写入固定文件名并返回字节数。
    #[test]
    fn saves_declaration_into_missing_directory() -> anyhow::Result<()> {
        let root = temp_dir("create");
        let directory = root.join("Downloads");
        let content = b"declare const cogx: 1;\n";
        let (path, bytes) = save_declaration(content, &directory)?;
        assert_eq!(path, directory.join("cogx.d.ts"));
        assert_eq!(bytes, content.len() as u64);
        assert_eq!(fs::read(&path)?, content);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：同名文件已存在时直接覆盖，不追加序号也不保留旧内容。
    #[test]
    fn overwrites_existing_declaration() -> anyhow::Result<()> {
        let root = temp_dir("overwrite");
        fs::create_dir_all(&root)?;
        let existing = root.join("cogx.d.ts");
        fs::write(&existing, "old declaration")?;
        let (path, bytes) = save_declaration(b"new declaration", &root)?;
        assert_eq!(path, existing);
        assert_eq!(bytes, 15);
        assert_eq!(fs::read_to_string(&path)?, "new declaration");
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
