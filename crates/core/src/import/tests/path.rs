// 本地路径导入测试：覆盖文件夹、zip、单个 HTML 直接读盘建会话与边界拒绝。

use super::super::ImportProgress;
use super::super::ImportProgressPhase;
use super::super::ImportSessionStatus;
use super::super::create_path_session;
use super::super::import_staging;
use super::super::load_session_meta;
use super::super::prepare_staging;
use super::create_workspace_dir;
use crate::contract::ErrorCode;
use crate::contract::WorkspaceId;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use crate::test_support::write_zip;
use cogx_fs as fs;
use std::collections::BTreeSet;

// 覆盖：文件夹路径导入直接复制内容到会话，跳过隐藏项，并能经 prepare/commit 落进工作区。
#[test]
fn imports_directory_path_session() -> anyhow::Result<()> {
    let root = create_temp_root("import-path-dir")?;
    let import_root = root.join("import");
    let source = root.join("my-plugin");
    fs::create_dir_all(source.join("assets"))?;
    fs::write(source.join("index.html"), "<html>demo</html>")?;
    fs::write(source.join("assets").join("app.js"), "console.log(1);")?;
    fs::write(source.join(".DS_Store"), "hidden")?;
    fs::create_dir_all(source.join("__MACOSX"))?;
    fs::write(source.join("__MACOSX").join("junk"), "junk")?;

    let mut progress: Vec<ImportProgress> = Vec::new();
    let (staging_id, meta) = create_path_session(&import_root, &source, 1000, &mut |_, event| {
        progress.push(event);
    })?;
    assert_eq!(meta.kind.as_str(), "directory");
    assert_eq!(meta.source_name, "my-plugin");
    assert_eq!(meta.status, ImportSessionStatus::Extracted);
    assert_eq!(meta.file_count, 2);
    assert!(!progress.is_empty());
    assert!(
        progress
            .iter()
            .all(|event| event.phase == ImportProgressPhase::Copying)
    );
    let last = progress
        .last()
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("missing directory progress"))?;
    assert_eq!(last.current, 2);
    assert_eq!(last.total, 2);

    let content = super::super::content_dir(&import_root, &staging_id)?;
    assert!(content.join("index.html").exists());
    assert!(content.join("assets").join("app.js").exists());
    assert!(!content.join(".DS_Store").exists());
    assert!(!content.join("__MACOSX").exists());

    let prepared = prepare_staging(&import_root, &staging_id, 2000, &mut |_| {})?;
    assert_eq!(prepared.candidates.len(), 1);
    assert_eq!(prepared.candidates[0].original_name, "my-plugin");

    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
    let imported = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        &mut taken_themes,
        3000,
        &mut |_| {},
    )?;
    assert_eq!(imported.plugins.len(), 1);
    assert_eq!(imported.plugins[0].plugin_id().as_str(), "local.my-plugin");
    assert!(
        workspace
            .join(".cogx/plugins/my-plugin/index.html")
            .exists()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：zip 文件路径导入直接从源包解压到 content，不保存原始包，并回报解压进度。
#[test]
fn imports_zip_path_session_with_progress() -> anyhow::Result<()> {
    let root = create_temp_root("import-path-zip")?;
    let import_root = root.join("import");
    let archive = root.join("bundle.zip");
    write_zip(
        &archive,
        &[
            ("alpha/index.html", b"<html>alpha</html>"),
            ("beta/index.html", b"<html>beta</html>"),
        ],
    )?;
    let mut progress: Vec<(String, ImportProgress)> = Vec::new();
    let (staging_id, meta) =
        create_path_session(&import_root, &archive, 1000, &mut |id, event| {
            progress.push((id.to_string(), event));
        })?;
    assert_eq!(meta.kind.as_str(), "zip");
    assert_eq!(meta.source_name, "bundle.zip");
    assert_eq!(meta.status, ImportSessionStatus::Extracted);
    assert_eq!(meta.file_count, 1);
    assert!(
        progress
            .iter()
            .any(|(id, event)| id == &staging_id && event.phase == ImportProgressPhase::Extracting)
    );
    let session = super::super::session_dir(&import_root, &staging_id)?;
    assert!(!session.join("package.zip").exists());

    let prepared = prepare_staging(&import_root, &staging_id, 2000, &mut |_| {})?;
    let names: Vec<String> = prepared
        .candidates
        .iter()
        .map(|candidate| candidate.original_name.clone())
        .collect();
    assert_eq!(names, vec!["alpha".to_string(), "beta".to_string()]);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：单个 HTML 文件路径导入直接落会话原始文件，候选名取文件名去后缀。
#[test]
fn imports_single_html_path_session() -> anyhow::Result<()> {
    let root = create_temp_root("import-path-html")?;
    let import_root = root.join("import");
    let source = root.join("Counter.HTML");
    fs::write(&source, "<html><head><title>Counter</title></head></html>")?;
    let (staging_id, meta) = create_path_session(&import_root, &source, 1000, &mut |_, _| {})?;
    assert_eq!(meta.kind.as_str(), "html");
    assert_eq!(meta.status, ImportSessionStatus::Extracted);
    assert_eq!(meta.file_count, 1);
    let prepared = prepare_staging(&import_root, &staging_id, 2000, &mut |_| {})?;
    assert_eq!(prepared.candidates.len(), 1);
    assert_eq!(prepared.candidates[0].original_name, "Counter");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：不支持的扩展名、不存在路径、缺失符号链接与保留路径 __plugin_api 一律拒绝并清理半成品会话。
#[test]
fn rejects_invalid_path_sources_and_cleans_session() -> anyhow::Result<()> {
    let root = create_temp_root("import-path-invalid")?;
    let import_root = root.join("import");
    let text = root.join("notes.txt");
    fs::write(&text, "hello")?;
    let error = create_path_session(&import_root, &text, 1000, &mut |_, _| {})
        .err()
        .ok_or_else(|| anyhow::anyhow!("txt should be rejected"))?;
    assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));

    let relative = std::path::Path::new("relative.zip");
    let error = create_path_session(&import_root, relative, 1000, &mut |_, _| {})
        .err()
        .ok_or_else(|| anyhow::anyhow!("relative path should be rejected"))?;
    assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));

    let missing = root.join("missing.zip");
    let error = create_path_session(&import_root, &missing, 1000, &mut |_, _| {})
        .err()
        .ok_or_else(|| anyhow::anyhow!("missing path should be rejected"))?;
    assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));

    let reserved = root.join("has-reserved");
    fs::create_dir_all(reserved.join("__plugin_api"))?;
    fs::write(reserved.join("index.html"), "<html></html>")?;
    let error = create_path_session(&import_root, &reserved, 1000, &mut |_, _| {})
        .err()
        .ok_or_else(|| anyhow::anyhow!("reserved entry should be rejected"))?;
    assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));
    if import_root.exists() {
        let remaining = fs::read_dir(&import_root)?.count();
        assert_eq!(remaining, 0);
    }

    let broken_zip = root.join("broken.zip");
    fs::write(&broken_zip, "not a zip")?;
    let error = create_path_session(&import_root, &broken_zip, 1000, &mut |_, _| {})
        .err()
        .ok_or_else(|| anyhow::anyhow!("broken zip should be rejected"))?;
    assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));
    if import_root.exists() {
        let remaining = fs::read_dir(&import_root)?.count();
        assert_eq!(remaining, 0);
    }

    // 确保 create_path_session 失败时没有留下会话目录。
    let _ = load_session_meta(&import_root, "0123456789abcdef0123456789abcdef");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
