use super::super::ImportProgress;
use super::super::ImportProgressPhase;
use super::super::ImportSessionStatus;
use super::super::import_staging;
use super::super::load_session_meta;
use super::super::prepare_staging;
use super::create_workspace_dir;
use super::create_zip_session;
use crate::contract::ErrorCode;
use crate::contract::WorkspaceId;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use cogx_fs as fs;
use std::collections::BTreeSet;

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
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
    let mut import_events: Vec<ImportProgress> = Vec::new();
    let imported = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        &mut taken_themes,
        3000,
        &mut |progress| {
            import_events.push(progress);
        },
    )?;
    assert_eq!(imported.plugins.len(), 2);
    assert_eq!(imported.plugins[0].original_name, "alpha");
    assert_eq!(imported.plugins[0].plugin_id().as_str(), "local.alpha");
    assert_eq!(imported.plugins[1].plugin_id().as_str(), "local.beta");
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
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
    taken.insert("alpha".to_string());
    let first = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        &mut taken_themes,
        2000,
        &mut |_| {},
    )?;
    assert_eq!(first.plugins[0].plugin_name.as_str(), "alpha-1");

    // 二次导入同一份缓存源码到工作区，再追号为 alpha-2
    let second = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        &mut taken_themes,
        3000,
        &mut |_| {},
    )?;
    assert_eq!(second.plugins[0].plugin_name.as_str(), "alpha-2");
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
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
    let imported = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &root_session,
        &mut taken,
        &mut taken_themes,
        1200,
        &mut |_| {},
    )?;
    assert_eq!(imported.plugins[0].plugin_name.as_str(), "my-plugin");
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
        &mut taken_themes,
        1200,
        &mut |_| {},
    );
    match result {
        Ok(_) => return Err(anyhow::anyhow!("depth two plugin should not import")),
        Err(error) => {
            assert!(error.to_string().contains("no plugin or theme detected"));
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
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
    let result = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        &mut taken_themes,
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
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
    let imported = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        &mut taken_themes,
        1200,
        &mut |_| {},
    )?;
    assert_eq!(imported.plugins.len(), 2);
    assert_eq!(imported.plugins[0].original_name, "MyTool");
    assert_eq!(imported.plugins[0].plugin_name.as_str(), "mytool");
    assert_eq!(imported.plugins[1].original_name, "我的工具");
    assert_eq!(imported.plugins[1].plugin_name.as_str(), "wo-de-gong-ju");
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

// 覆盖：zip 中插件目录含保留项 __plugin_api 时整个目录被拒绝。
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
            ("bad/__plugin_api/secret.txt", b"nope"),
        ],
        1000,
    )?;
    let prepared = prepare_staging(&import_root, &staging_id, 1100, &mut |_| {})?;
    assert!(prepared.candidates.is_empty());
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
    let result = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        &mut taken_themes,
        1200,
        &mut |_| {},
    );
    match result {
        Ok(_) => return Err(anyhow::anyhow!("reserved zip plugin should fail")),
        Err(error) => assert!(error.to_string().contains("__plugin_api")),
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
