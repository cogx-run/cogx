// 源码导入管线单元测试：覆盖会话记录、启动扫描、zip 解压准备、命名追号、HTML 与目录导入、失败回滚。

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use super::ImportKind;
use super::ImportProgress;
use super::ImportProgressPhase;
use super::ImportSessionStatus;
use super::StaleSessionOutcome;
use super::content_dir;
use super::create_clipboard_session;
use super::create_session;
use super::import_staging;
use super::load_session_meta;
use super::prepare_staging;
use super::raw_file_path;
use super::save_session_meta;
use super::scan_stale_sessions;
use super::validate_source_name;
use super::validate_staging_id;
use crate::contract::ErrorCode;
use crate::contract::WorkspaceId;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use crate::test_support::write_zip;

// 准备一个最小工作区目录：含 `.cogx/plugins` 与 `.cogx/cache`。
fn create_workspace_dir(root: &Path) -> anyhow::Result<PathBuf> {
    let workspace = root.join("workspace");
    fs::create_dir_all(workspace.join(".cogx").join("plugins"))?;
    fs::create_dir_all(workspace.join(".cogx").join("cache"))?;
    Ok(workspace)
}

// 在导入缓存区构造一个处于 uploaded 状态的 zip 会话。
fn create_zip_session(
    import_root: &Path,
    source_name: &str,
    entries: &[(&str, &[u8])],
    now_ms: i64,
) -> anyhow::Result<String> {
    let (staging_id, mut meta) =
        create_session(import_root, ImportKind::Zip, source_name, None, now_ms)?;
    let Some(raw_path) = raw_file_path(import_root, &staging_id, ImportKind::Zip)? else {
        return Err(anyhow::anyhow!("missing zip raw path"));
    };
    write_zip(&raw_path, entries)?;
    let size = fs::metadata(&raw_path)?.len();
    meta.status = ImportSessionStatus::Uploaded;
    meta.size_bytes = size;
    meta.file_count = 1;
    meta.updated_at = now_ms;
    save_session_meta(import_root, &staging_id, &meta)?;
    Ok(staging_id)
}

// 在导入缓存区构造一个目录上传会话，文件按相对路径写入 content。
fn create_directory_session(
    import_root: &Path,
    source_name: &str,
    files: &[(&str, &[u8])],
    now_ms: i64,
) -> anyhow::Result<String> {
    let (staging_id, mut meta) = create_session(
        import_root,
        ImportKind::Directory,
        source_name,
        None,
        now_ms,
    )?;
    let content = content_dir(import_root, &staging_id)?;
    let mut total: u64 = 0;
    for (relative, bytes) in files {
        let mut target = content.clone();
        for segment in relative.split('/') {
            target.push(segment);
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, bytes)?;
        total = total.saturating_add(bytes.len() as u64);
    }
    meta.size_bytes = total;
    meta.file_count = files.len() as u64;
    meta.updated_at = now_ms;
    save_session_meta(import_root, &staging_id, &meta)?;
    Ok(staging_id)
}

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

// 覆盖：zip 解压准备后可导入多个插件，文件完整落盘并追加导入历史与进度。
#[test]
fn prepares_zip_and_imports_multiple_plugins_into_workspace() -> anyhow::Result<()> {
    let root = create_temp_root("import-zip")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_zip_session(
        &import_root,
        "bundle.zip",
        &[
            ("alpha/", b""),
            ("alpha/index.html", b"<html>alpha</html>"),
            ("alpha/assets/app.js", b"console.log(1)"),
            ("beta/index.html", b"<html>beta</html>"),
        ],
        1000,
    )?;

    let mut extract_events: Vec<ImportProgress> = Vec::new();
    let prepared = prepare_staging(&import_root, &staging_id, 2000, &mut |progress| {
        extract_events.push(progress);
    })?;
    assert_eq!(prepared.meta.status, ImportSessionStatus::Extracted);
    assert_eq!(prepared.candidates.len(), 2);
    assert_eq!(prepared.candidates[0].original_name, "alpha");
    assert_eq!(prepared.candidates[1].original_name, "beta");
    assert!(!extract_events.is_empty());
    assert!(
        extract_events
            .iter()
            .all(|item| item.phase == ImportProgressPhase::Extracting)
    );

    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut import_events: Vec<ImportProgress> = Vec::new();
    let plugins = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        3000,
        &mut |progress| {
            import_events.push(progress);
        },
    )?;
    assert_eq!(plugins.len(), 2);
    assert_eq!(plugins[0].original_name, "alpha");
    assert_eq!(plugins[0].plugin_id().as_str(), "local.alpha");
    assert_eq!(plugins[1].plugin_id().as_str(), "local.beta");
    assert!(taken.contains("alpha"));
    assert!(taken.contains("beta"));
    let plugin_dir = workspace.join(".cogx").join("plugins").join("alpha");
    assert_eq!(
        fs::read_to_string(plugin_dir.join("index.html"))?,
        "<html>alpha</html>"
    );
    assert_eq!(
        fs::read_to_string(plugin_dir.join("assets").join("app.js"))?,
        "console.log(1)"
    );
    assert!(
        workspace
            .join(".cogx")
            .join("plugins")
            .join("beta")
            .join("index.html")
            .is_file()
    );
    assert_eq!(import_events.len(), 2);
    assert_eq!(import_events[1].current, 2);
    assert_eq!(import_events[1].total, 2);
    assert_eq!(import_events[1].phase, ImportProgressPhase::Importing);

    let meta = load_session_meta(&import_root, &staging_id)?;
    assert_eq!(meta.status, ImportSessionStatus::Imported);
    assert!(meta.error.is_none());
    assert_eq!(meta.imports.len(), 1);
    assert_eq!(meta.imports[0].workspace_id, workspace_id);
    assert_eq!(meta.imports[0].imported_at, 3000);
    assert_eq!(meta.imports[0].plugins.len(), 2);
    assert_eq!(meta.imports[0].plugins[0].source.as_str(), "local");
    assert_eq!(meta.imports[0].plugins[0].plugin_name.as_str(), "alpha");
    // 导入完成后工作区临时缓存目录不残留
    assert!(
        !workspace
            .join(".cogx")
            .join("cache")
            .join("import")
            .join(&staging_id)
            .exists()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：二次导入继续追号并追加 imports 记录，不覆盖历史。
#[test]
fn reimport_appends_history_and_suffixes_conflicting_names() -> anyhow::Result<()> {
    let root = create_temp_root("import-reimport")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_zip_session(
        &import_root,
        "alpha.zip",
        &[("alpha/index.html", b"<html>v1</html>")],
        1000,
    )?;
    prepare_staging(&import_root, &staging_id, 1500, &mut |_| {})?;

    // 工作区已存在同名插件，导入应追号 alpha-1
    let existing = workspace.join(".cogx").join("plugins").join("alpha");
    fs::create_dir_all(&existing)?;
    fs::write(existing.join("index.html"), "<html>old</html>")?;
    let mut taken: BTreeSet<String> = BTreeSet::new();
    taken.insert("alpha".to_string());
    let first = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        2000,
        &mut |_| {},
    )?;
    assert_eq!(first[0].plugin_name.as_str(), "alpha-1");

    // 二次导入同一份缓存源码到工作区，再追号为 alpha-2
    let second = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        3000,
        &mut |_| {},
    )?;
    assert_eq!(second[0].plugin_name.as_str(), "alpha-2");
    assert!(
        workspace
            .join(".cogx")
            .join("plugins")
            .join("alpha-2")
            .join("index.html")
            .is_file()
    );
    assert_eq!(
        fs::read_to_string(existing.join("index.html"))?,
        "<html>old</html>"
    );

    let meta = load_session_meta(&import_root, &staging_id)?;
    assert_eq!(meta.status, ImportSessionStatus::Imported);
    assert_eq!(meta.imports.len(), 2);
    assert_eq!(meta.imports[0].plugins[0].plugin_name.as_str(), "alpha-1");
    assert_eq!(meta.imports[1].plugins[0].plugin_name.as_str(), "alpha-2");
    assert_eq!(meta.imports[1].imported_at, 3000);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：zip 根目录含入口时用包名；二级目录超出扫描深度；一级子目录正常识别。
#[test]
fn zip_root_uses_package_name_and_ignores_depth_two() -> anyhow::Result<()> {
    let root = create_temp_root("import-depth")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;

    let root_session = create_zip_session(
        &import_root,
        "My Plugin.ZIP",
        &[("index.html", b"<html>root</html>")],
        1000,
    )?;
    let prepared = prepare_staging(&import_root, &root_session, 1100, &mut |_| {})?;
    assert_eq!(prepared.candidates.len(), 1);
    assert_eq!(prepared.candidates[0].original_name, "My Plugin");
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let plugins = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &root_session,
        &mut taken,
        1200,
        &mut |_| {},
    )?;
    assert_eq!(plugins[0].plugin_name.as_str(), "my-plugin");
    assert!(
        workspace
            .join(".cogx")
            .join("plugins")
            .join("my-plugin")
            .join("index.html")
            .is_file()
    );

    // 二级目录 group/inner/index.html 不被识别
    let deep_session = create_zip_session(
        &import_root,
        "deep.zip",
        &[("group/inner/index.html", b"<html>deep</html>")],
        1000,
    )?;
    let prepared = prepare_staging(&import_root, &deep_session, 1100, &mut |_| {})?;
    assert!(prepared.candidates.is_empty());
    let result = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &deep_session,
        &mut taken,
        1200,
        &mut |_| {},
    );
    match result {
        Ok(_) => return Err(anyhow::anyhow!("depth two plugin should not import")),
        Err(error) => {
            assert!(error.to_string().contains("no index.html detected"));
            assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));
        }
    }
    let failed_meta = load_session_meta(&import_root, &deep_session)?;
    assert_eq!(failed_meta.status, ImportSessionStatus::ImportFailed);
    assert!(failed_meta.error.is_some());

    // 一级子目录 group/index.html 可以识别
    let one_level = create_zip_session(
        &import_root,
        "wrapper.zip",
        &[("group/index.html", b"<html>ok</html>")],
        1000,
    )?;
    let prepared = prepare_staging(&import_root, &one_level, 1100, &mut |_| {})?;
    assert_eq!(prepared.candidates.len(), 1);
    assert_eq!(prepared.candidates[0].original_name, "group");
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

// 覆盖：没有 index.html 与含保留项 __cogxapi 给出不同的失败原因并标记导入失败。
#[test]
fn missing_index_and_reserved_entry_are_rejected() -> anyhow::Result<()> {
    let root = create_temp_root("import-invalid")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;

    let no_index = create_directory_session(
        &import_root,
        "plain",
        &[("docs/readme.txt", b"hello")],
        1000,
    )?;
    let prepared = prepare_staging(&import_root, &no_index, 1100, &mut |_| {})?;
    assert_eq!(prepared.meta.status, ImportSessionStatus::Extracted);
    assert!(prepared.candidates.is_empty());
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let result = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &no_index,
        &mut taken,
        1200,
        &mut |_| {},
    );
    match result {
        Ok(_) => return Err(anyhow::anyhow!("missing index should fail")),
        Err(error) => assert!(error.to_string().contains("no index.html detected")),
    }
    let meta = load_session_meta(&import_root, &no_index)?;
    assert_eq!(meta.status, ImportSessionStatus::ImportFailed);
    assert!(meta.error.unwrap_or_default().contains("no index.html"));

    let reserved = create_directory_session(
        &import_root,
        "bundle",
        &[
            ("bad/index.html", b"<html></html>"),
            ("bad/__cogxapi/secret.txt", b"nope"),
        ],
        1000,
    )?;
    let prepared = prepare_staging(&import_root, &reserved, 1100, &mut |_| {})?;
    assert!(prepared.candidates.is_empty());
    let result = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &reserved,
        &mut taken,
        1200,
        &mut |_| {},
    );
    match result {
        Ok(_) => return Err(anyhow::anyhow!("reserved entry should fail")),
        Err(error) => assert!(error.to_string().contains("__cogxapi")),
    }
    assert!(!workspace.join(".cogx").join("plugins").join("bad").exists());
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

// 覆盖：目标插件目录意外被占用时导入回滚，不覆盖已有内容并标记失败。
#[test]
fn import_failure_rolls_back_on_target_conflict() -> anyhow::Result<()> {
    let root = create_temp_root("import-conflict")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_zip_session(
        &import_root,
        "alpha.zip",
        &[("alpha/index.html", b"<html>new</html>")],
        1000,
    )?;
    prepare_staging(&import_root, &staging_id, 1100, &mut |_| {})?;
    // 绕过 taken 预占直接放一个同名目录，验证写入阶段的冲突回滚
    let existing = workspace.join(".cogx").join("plugins").join("alpha");
    fs::create_dir_all(&existing)?;
    fs::write(existing.join("index.html"), "<html>existing</html>")?;
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let result = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        1200,
        &mut |_| {},
    );
    assert!(result.is_err());
    assert!(taken.is_empty());
    assert_eq!(
        fs::read_to_string(existing.join("index.html"))?,
        "<html>existing</html>"
    );
    let meta = load_session_meta(&import_root, &staging_id)?;
    assert_eq!(meta.status, ImportSessionStatus::ImportFailed);
    assert!(meta.imports.is_empty());
    assert!(
        !workspace
            .join(".cogx")
            .join("cache")
            .join("import")
            .join(&staging_id)
            .exists()
    );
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

// 覆盖：插件目录内出现符号链接时导入失败并回滚。
#[cfg(unix)]
#[test]
fn symlink_in_plugin_directory_is_rejected() -> anyhow::Result<()> {
    let root = create_temp_root("import-symlink")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_directory_session(
        &import_root,
        "bundle",
        &[("plugin/index.html", b"<html>ok</html>")],
        1000,
    )?;
    let content = content_dir(&import_root, &staging_id)?;
    std::os::unix::fs::symlink("/etc/passwd", content.join("plugin").join("link"))?;
    prepare_staging(&import_root, &staging_id, 1100, &mut |_| {})?;
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let result = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        1200,
        &mut |_| {},
    );
    assert!(result.is_err());
    assert!(
        !workspace
            .join(".cogx")
            .join("plugins")
            .join("plugin")
            .exists()
    );
    let meta = load_session_meta(&import_root, &staging_id)?;
    assert_eq!(meta.status, ImportSessionStatus::ImportFailed);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：源名校验规整空白并拒绝空串、分隔符、控制字符与超长输入。
#[test]
fn validates_source_names_in_core() -> anyhow::Result<()> {
    assert_eq!(validate_source_name("  我的工具.zip  ")?, "我的工具.zip");
    for bad in ["", "   ", "a/b.zip", "a\\b.zip", "bad\u{0007}name"] {
        let result = validate_source_name(bad);
        match result {
            Ok(_) => return Err(anyhow::anyhow!("source name should be rejected: {bad}")),
            Err(error) => assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument)),
        }
    }
    let long_name = "a".repeat(201);
    assert!(validate_source_name(&long_name).is_err());
    let max_name = "a".repeat(200);
    assert_eq!(validate_source_name(&max_name)?, max_name);
    Ok(())
}

// 覆盖：多插件导入中第二个失败时回滚已写入的第一个与追号占位。
#[test]
fn multi_plugin_failure_rolls_back_previous_plugins() -> anyhow::Result<()> {
    let root = create_temp_root("import-rollback-batch")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_zip_session(
        &import_root,
        "bundle.zip",
        &[
            ("alpha/index.html", b"<html>a</html>"),
            ("beta/index.html", b"<html>b</html>"),
        ],
        1000,
    )?;
    prepare_staging(&import_root, &staging_id, 1100, &mut |_| {})?;
    let existing_beta = workspace.join(".cogx").join("plugins").join("beta");
    fs::create_dir_all(&existing_beta)?;
    fs::write(existing_beta.join("index.html"), "<html>existing</html>")?;
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let result = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        1200,
        &mut |_| {},
    );
    assert!(result.is_err());
    assert!(taken.is_empty());
    assert!(
        !workspace
            .join(".cogx")
            .join("plugins")
            .join("alpha")
            .exists()
    );
    assert_eq!(
        fs::read_to_string(existing_beta.join("index.html"))?,
        "<html>existing</html>"
    );
    let meta = load_session_meta(&import_root, &staging_id)?;
    assert_eq!(meta.status, ImportSessionStatus::ImportFailed);
    assert!(meta.imports.is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：中文目录名清洗为拼音、英文大写转小写，另覆盖 zip 含保留项被拒绝。
#[test]
fn imports_chinese_and_uppercase_names_with_cleaning() -> anyhow::Result<()> {
    let root = create_temp_root("import-names")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_zip_session(
        &import_root,
        "bundle.zip",
        &[
            ("我的工具/index.html", b"<html>cn</html>"),
            ("MyTool/index.html", b"<html>en</html>"),
        ],
        1000,
    )?;
    prepare_staging(&import_root, &staging_id, 1100, &mut |_| {})?;
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let plugins = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        1200,
        &mut |_| {},
    )?;
    assert_eq!(plugins.len(), 2);
    assert_eq!(plugins[0].original_name, "MyTool");
    assert_eq!(plugins[0].plugin_name.as_str(), "mytool");
    assert_eq!(plugins[1].original_name, "我的工具");
    assert_eq!(plugins[1].plugin_name.as_str(), "wo-de-gong-ju");
    assert!(
        workspace
            .join(".cogx")
            .join("plugins")
            .join("wo-de-gong-ju")
            .join("index.html")
            .is_file()
    );
    assert!(
        workspace
            .join(".cogx")
            .join("plugins")
            .join("mytool")
            .join("index.html")
            .is_file()
    );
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

// 覆盖：zip 中插件目录含保留项 __cogxapi 时整个目录被拒绝。
#[test]
fn zip_reserved_entry_plugin_is_rejected() -> anyhow::Result<()> {
    let root = create_temp_root("import-zip-reserved")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_zip_session(
        &import_root,
        "bundle.zip",
        &[
            ("bad/index.html", b"<html></html>"),
            ("bad/__cogxapi/secret.txt", b"nope"),
        ],
        1000,
    )?;
    let prepared = prepare_staging(&import_root, &staging_id, 1100, &mut |_| {})?;
    assert!(prepared.candidates.is_empty());
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let result = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        1200,
        &mut |_| {},
    );
    match result {
        Ok(_) => return Err(anyhow::anyhow!("reserved zip plugin should fail")),
        Err(error) => assert!(error.to_string().contains("__cogxapi")),
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
