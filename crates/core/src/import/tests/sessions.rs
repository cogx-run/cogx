use super::super::ImportKind;
use super::super::ImportSessionStatus;
use super::super::StaleSessionOutcome;
use super::super::create_clipboard_session;
use super::super::create_session;
use super::super::import_staging;
use super::super::load_session_meta;
use super::super::prepare_staging;
use super::super::raw_file_path;
use super::super::save_session_meta;
use super::super::scan_stale_sessions;
use super::super::validate_staging_id;
use super::create_directory_session;
use super::create_workspace_dir;
use crate::contract::ErrorCode;
use crate::contract::WorkspaceId;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use cogx_fs as fs;
use std::collections::BTreeSet;

// 覆盖：会话记录落盘字段完整往返，staging_id 校验挡住越界名。
#[test]
fn session_meta_round_trips_and_validates_staging_id() -> anyhow::Result<()> {
    let root = create_temp_root("import-session")?;
    let import_root = root.join("import");
    let (staging_id, mut meta) =
        create_session(&import_root, ImportKind::Zip, "demo.zip", Some(2048), 1000)?;
    assert_eq!(meta.status, ImportSessionStatus::Uploading);
    assert_eq!(meta.source_name, "demo.zip");
    assert_eq!(meta.declared_size_bytes, Some(2048));
    assert_eq!(meta.created_at, 1000);
    validate_staging_id(&staging_id)?;
    assert!(validate_staging_id("../escape").is_err());
    assert!(validate_staging_id("short").is_err());

    meta.size_bytes = 512;
    meta.updated_at = 2000;
    save_session_meta(&import_root, &staging_id, &meta)?;
    let loaded = load_session_meta(&import_root, &staging_id)?;
    assert_eq!(loaded, meta);

    let missing_id = "0123456789abcdef0123456789abcdef";
    let missing = load_session_meta(&import_root, missing_id);
    match missing {
        Ok(_) => return Err(anyhow::anyhow!("missing meta should fail")),
        Err(error) => assert_eq!(error_code(&error), Some(ErrorCode::NotFound)),
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：启动扫描只把进行中的会话标中断并记结果，不删除缓存文件，损坏记录单独上报。
#[test]
fn startup_scan_marks_transient_sessions_without_deleting_files() -> anyhow::Result<()> {
    let root = create_temp_root("import-stale")?;
    let import_root = root.join("import");

    let (uploading_id, mut uploading_meta) =
        create_session(&import_root, ImportKind::Zip, "one.zip", None, 100)?;
    let raw = raw_file_path(&import_root, &uploading_id, ImportKind::Zip)?.unwrap_or_default();
    fs::write(&raw, b"partial-bytes")?;
    uploading_meta.size_bytes = 13;
    save_session_meta(&import_root, &uploading_id, &uploading_meta)?;

    let (extracting_id, mut extracting_meta) =
        create_session(&import_root, ImportKind::Zip, "two.zip", None, 100)?;
    extracting_meta.status = ImportSessionStatus::Extracting;
    save_session_meta(&import_root, &extracting_id, &extracting_meta)?;

    let (extracted_id, mut extracted_meta) =
        create_session(&import_root, ImportKind::Directory, "done", None, 100)?;
    extracted_meta.status = ImportSessionStatus::Extracted;
    save_session_meta(&import_root, &extracted_id, &extracted_meta)?;

    let corrupt_id = "abcdefabcdefabcdefabcdefabcdefab";
    let corrupt_dir = import_root.join(corrupt_id);
    fs::create_dir_all(&corrupt_dir)?;
    fs::write(corrupt_dir.join("meta.json"), "{broken")?;

    let outcomes = scan_stale_sessions(&import_root, 999)?;
    assert_eq!(outcomes.len(), 3);
    let mut interrupted_count = 0;
    let mut corrupted_count = 0;
    for outcome in &outcomes {
        match outcome {
            StaleSessionOutcome::Interrupted {
                staging_id,
                kind,
                source_name,
                size_bytes,
            } => {
                assert_eq!(*kind, ImportKind::Zip);
                assert!(staging_id == &uploading_id || staging_id == &extracting_id);
                if staging_id == &uploading_id {
                    assert_eq!(source_name, "one.zip");
                    assert_eq!(*size_bytes, 13);
                }
                interrupted_count += 1;
            }
            StaleSessionOutcome::Corrupted { staging_id } => {
                assert_eq!(staging_id, corrupt_id);
                corrupted_count += 1;
            }
        }
    }
    assert_eq!(interrupted_count, 2);
    assert_eq!(corrupted_count, 1);

    let uploaded = load_session_meta(&import_root, &uploading_id)?;
    assert_eq!(uploaded.status, ImportSessionStatus::Interrupted);
    assert!(uploaded.error.is_some());
    assert_eq!(uploaded.updated_at, 999);
    let extracting = load_session_meta(&import_root, &extracting_id)?;
    assert_eq!(extracting.status, ImportSessionStatus::Interrupted);
    let extracted = load_session_meta(&import_root, &extracted_id)?;
    assert_eq!(extracted.status, ImportSessionStatus::Extracted);
    // 缓存文件不主动删除
    assert!(raw.exists());
    assert!(corrupt_dir.join("meta.json").exists());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：剪贴板 HTML 按标题取名并落成 index.html；显式名字优先；单 HTML 文件按文件名清洗。
#[test]
fn html_sessions_become_index_html_with_cleaned_names() -> anyhow::Result<()> {
    let root = create_temp_root("import-html")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let html = "<html><head><title>我的便签</title></head><body>ok</body></html>";

    let (clipboard_id, clipboard_meta) = create_clipboard_session(&import_root, None, html, 1000)?;
    assert_eq!(clipboard_meta.source_name, "我的便签");
    assert_eq!(clipboard_meta.status, ImportSessionStatus::Extracted);
    assert_eq!(clipboard_meta.file_count, 1);
    prepare_staging(&import_root, &clipboard_id, 1100, &mut |_| {})?;
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let plugins = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &clipboard_id,
        &mut taken,
        1200,
        &mut |_| {},
    )?;
    assert_eq!(plugins[0].plugin_name.as_str(), "wo-de-bian-qian");
    assert_eq!(
        fs::read_to_string(
            workspace
                .join(".cogx")
                .join("plugins")
                .join("wo-de-bian-qian")
                .join("index.html")
        )?,
        html
    );

    // 显式传入名字时优先使用名字
    let (named_id, named_meta) =
        create_clipboard_session(&import_root, Some("  Custom Name  "), "<html></html>", 1000)?;
    assert_eq!(named_meta.source_name, "Custom Name");
    let plugins = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &named_id,
        &mut taken,
        1200,
        &mut |_| {},
    )?;
    assert_eq!(plugins[0].plugin_name.as_str(), "custom-name");

    // 单 HTML 文件上传：source_name 为原文件名，导入后落成 index.html
    let (file_id, mut file_meta) = create_session(
        &import_root,
        ImportKind::Html,
        "Hello Page.html",
        Some(14),
        1000,
    )?;
    let Some(raw_path) = raw_file_path(&import_root, &file_id, ImportKind::Html)? else {
        return Err(anyhow::anyhow!("missing html raw path"));
    };
    fs::write(&raw_path, "<html>file</html>")?;
    file_meta.status = ImportSessionStatus::Extracted;
    file_meta.size_bytes = 18;
    file_meta.file_count = 1;
    save_session_meta(&import_root, &file_id, &file_meta)?;
    let prepared = prepare_staging(&import_root, &file_id, 1100, &mut |_| {})?;
    assert_eq!(prepared.candidates[0].original_name, "Hello Page");
    let plugins = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &file_id,
        &mut taken,
        1200,
        &mut |_| {},
    )?;
    assert_eq!(plugins[0].plugin_name.as_str(), "hello-page");
    assert!(
        workspace
            .join(".cogx")
            .join("plugins")
            .join("hello-page")
            .join("index.html")
            .is_file()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：目录上传态经 prepare 标记就绪后，按一级子目录导入插件。
#[test]
fn directory_upload_requires_prepare_before_import() -> anyhow::Result<()> {
    let root = create_temp_root("import-dir")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_directory_session(
        &import_root,
        "bundle",
        &[
            ("sub/index.html", b"<html>sub</html>"),
            ("sub/style.css", b"body{}"),
        ],
        1000,
    )?;
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let early = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        1100,
        &mut |_| {},
    );
    assert!(early.is_err());

    let prepared = prepare_staging(&import_root, &staging_id, 1200, &mut |_| {})?;
    assert_eq!(prepared.meta.status, ImportSessionStatus::Extracted);
    assert_eq!(prepared.candidates.len(), 1);
    assert_eq!(prepared.candidates[0].original_name, "sub");
    let plugins = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        1300,
        &mut |_| {},
    )?;
    assert_eq!(plugins[0].plugin_name.as_str(), "sub");
    assert_eq!(
        fs::read_to_string(
            workspace
                .join(".cogx")
                .join("plugins")
                .join("sub")
                .join("style.css")
        )?,
        "body{}"
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：损坏 zip 标记 failed 并保留缓存文件，可重新上传或由缓存管理清理。
#[test]
fn invalid_zip_marks_session_failed_and_keeps_cached_files() -> anyhow::Result<()> {
    let root = create_temp_root("import-bad-zip")?;
    let import_root = root.join("import");
    let (staging_id, mut meta) =
        create_session(&import_root, ImportKind::Zip, "broken.zip", None, 1000)?;
    let raw_path = raw_file_path(&import_root, &staging_id, ImportKind::Zip)?;
    let raw_path = match raw_path {
        Some(value) => value,
        None => return Err(anyhow::anyhow!("missing zip raw path")),
    };
    fs::write(&raw_path, b"not a zip")?;
    meta.status = ImportSessionStatus::Uploaded;
    save_session_meta(&import_root, &staging_id, &meta)?;
    let result = prepare_staging(&import_root, &staging_id, 1100, &mut |_| {});
    assert!(result.is_err());
    let failed = load_session_meta(&import_root, &staging_id)?;
    assert_eq!(failed.status, ImportSessionStatus::Failed);
    assert!(failed.error.is_some());
    assert!(raw_path.exists());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：未上传完成的会话不能 prepare 或导入。
#[test]
fn unfinished_upload_rejects_prepare_and_import() -> anyhow::Result<()> {
    let root = create_temp_root("import-unfinished")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let (staging_id, _meta) =
        create_session(&import_root, ImportKind::Zip, "pending.zip", None, 1000)?;
    let prepared = prepare_staging(&import_root, &staging_id, 1100, &mut |_| {});
    assert!(prepared.is_err());
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let imported = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        1200,
        &mut |_| {},
    );
    assert!(imported.is_err());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：缺失/损坏会话记录的错误码；启动扫描忽略普通文件与非法目录；剪贴板无标题兜底。
#[test]
fn handles_missing_corrupt_meta_and_clipboard_fallback() -> anyhow::Result<()> {
    let root = create_temp_root("import-edge")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;

    let missing_id = "0123456789abcdef0123456789abcdef";
    match load_session_meta(&import_root, missing_id) {
        Ok(_) => return Err(anyhow::anyhow!("missing session should fail")),
        Err(error) => assert_eq!(error_code(&error), Some(ErrorCode::NotFound)),
    }
    let corrupt_id = "abcdefabcdefabcdefabcdefabcdefab";
    let corrupt_dir = import_root.join(corrupt_id);
    fs::create_dir_all(&corrupt_dir)?;
    fs::write(corrupt_dir.join("meta.json"), "{broken")?;
    match load_session_meta(&import_root, corrupt_id) {
        Ok(_) => return Err(anyhow::anyhow!("corrupt session should fail")),
        Err(error) => assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument)),
    }
    // 启动扫描：普通文件与非法命名目录被忽略，损坏 meta 归一为 Corrupted
    fs::write(import_root.join("stray.txt"), b"x")?;
    fs::create_dir_all(import_root.join("Bad_Dir"))?;
    let outcomes = scan_stale_sessions(&import_root, 1000)?;
    assert_eq!(outcomes.len(), 1);
    assert_eq!(
        outcomes[0],
        StaleSessionOutcome::Corrupted {
            staging_id: corrupt_id.to_string()
        }
    );

    // 剪贴板未给名字且 HTML 没有 title：source_name 兜底 clipboard
    let (clipboard_id, meta) =
        create_clipboard_session(&import_root, None, "<html><body>plain</body></html>", 1000)?;
    assert_eq!(meta.source_name, "clipboard");
    prepare_staging(&import_root, &clipboard_id, 1100, &mut |_| {})?;
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let plugins = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &clipboard_id,
        &mut taken,
        1200,
        &mut |_| {},
    )?;
    assert_eq!(plugins[0].plugin_name.as_str(), "clipboard");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
