use super::super::ImportSessionStatus;
#[cfg(unix)]
use super::super::content_dir;
use super::super::import_staging;
use super::super::load_session_meta;
use super::super::prepare_staging;
use super::super::validate_source_name;
use super::create_directory_session;
use super::create_workspace_dir;
use super::create_zip_session;
use crate::contract::ErrorCode;
use crate::contract::WorkspaceId;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use cogx_fs as fs;
use std::collections::BTreeSet;

// 覆盖：没有 index.html 与含保留项 __plugin_api 给出不同的失败原因并标记导入失败。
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
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
    let result = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &no_index,
        &mut taken,
        &mut taken_themes,
        1200,
        &mut |_| {},
    );
    match result {
        Ok(_) => return Err(anyhow::anyhow!("missing index should fail")),
        Err(error) => assert!(error.to_string().contains("no plugin or theme detected")),
    }
    let meta = load_session_meta(&import_root, &no_index)?;
    assert_eq!(meta.status, ImportSessionStatus::ImportFailed);
    assert!(
        meta.error
            .unwrap_or_default()
            .contains("no plugin or theme detected")
    );

    let reserved = create_directory_session(
        &import_root,
        "bundle",
        &[
            ("bad/index.html", b"<html></html>"),
            ("bad/__plugin_api/secret.txt", b"nope"),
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
        &mut taken_themes,
        1200,
        &mut |_| {},
    );
    match result {
        Ok(_) => return Err(anyhow::anyhow!("reserved entry should fail")),
        Err(error) => assert!(error.to_string().contains("__plugin_api")),
    }
    assert!(!workspace.join(".cogx").join("plugins").join("bad").exists());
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
    assert_eq!(
        fs::read_to_string(existing.join("index.html"))?,
        "<html>existing</html>"
    );
    let meta = load_session_meta(&import_root, &staging_id)?;
    assert_eq!(meta.status, ImportSessionStatus::ImportFailed);
    assert!(meta.imports.is_empty());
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
