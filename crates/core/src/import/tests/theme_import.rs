// 主题源码导入测试：覆盖 zip/目录同时识别插件与主题、根主题包、非法主题忽略与重名追号。

use super::super::ImportResourceKind;
use super::super::import_staging;
use super::super::load_session_meta;
use super::super::prepare_staging;
use super::create_directory_session;
use super::create_workspace_dir;
use super::create_zip_session;
use crate::contract::WorkspaceId;
use crate::test_support::create_temp_root;
use cogx_fs as fs;
use std::collections::BTreeSet;

const THEME_META: &[u8] =
    br#"{"title":"\u6696\u8272\u4e3b\u9898","ui":["*"],"style":{"common":["theme.css"]}}"#;
const THEME_CSS: &[u8] = b":root { --warm: 1; }";

// 覆盖：zip 同时包含插件与主题时，prepare 返回两类候选，commit 分别落盘并写入历史。
#[test]
fn zip_imports_plugin_and_theme_together() -> anyhow::Result<()> {
    let root = create_temp_root("import-theme-zip")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_zip_session(
        &import_root,
        "bundle.zip",
        &[
            ("alpha/index.html", b"<html>alpha</html>"),
            ("warm-theme/meta.json", THEME_META),
            ("warm-theme/theme.css", THEME_CSS),
        ],
        1000,
    )?;
    let prepared = prepare_staging(&import_root, &staging_id, 1100, &mut |_| {})?;
    assert_eq!(prepared.candidates.len(), 2);
    let plugin = prepared
        .candidates
        .iter()
        .find(|candidate| candidate.kind == ImportResourceKind::Plugin)
        .ok_or_else(|| anyhow::anyhow!("plugin candidate missing"))?;
    assert_eq!(plugin.original_name, "alpha");
    let theme = prepared
        .candidates
        .iter()
        .find(|candidate| candidate.kind == ImportResourceKind::Theme)
        .ok_or_else(|| anyhow::anyhow!("theme candidate missing"))?;
    assert_eq!(theme.original_name, "warm-theme");
    assert_eq!(theme.title.as_deref(), Some("暖色主题"));

    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
    let imported = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        &mut taken_themes,
        2000,
        &mut |_| {},
    )?;
    assert_eq!(imported.plugins.len(), 1);
    assert_eq!(imported.plugins[0].plugin_name.as_str(), "alpha");
    assert_eq!(imported.themes.len(), 1);
    assert_eq!(imported.themes[0].original_name, "warm-theme");
    assert_eq!(imported.themes[0].theme_name.as_str(), "warm-theme");
    assert_eq!(imported.themes[0].theme_id(), "local.warm-theme");
    assert!(taken.contains("alpha"));
    assert!(taken_themes.contains("warm-theme"));
    assert!(
        workspace
            .join(".cogx")
            .join("plugins")
            .join("alpha")
            .join("index.html")
            .is_file()
    );
    assert!(
        workspace
            .join(".cogx")
            .join("themes")
            .join("warm-theme")
            .join("meta.json")
            .is_file()
    );
    assert!(
        !workspace
            .join(".cogx")
            .join("plugins")
            .join("warm-theme")
            .exists()
    );

    let meta = load_session_meta(&import_root, &staging_id)?;
    assert_eq!(meta.imports.len(), 1);
    assert_eq!(meta.imports[0].plugins[0].plugin_name.as_str(), "alpha");
    assert_eq!(meta.imports[0].themes.len(), 1);
    assert_eq!(meta.imports[0].themes[0].theme_name.as_str(), "warm-theme");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：zip 根目录就是主题包时用包名作为原始名，标题取 meta.json，目录名清洗后落盘。
#[test]
fn root_theme_zip_uses_package_name_and_meta_title() -> anyhow::Result<()> {
    let root = create_temp_root("import-theme-root")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_zip_session(
        &import_root,
        "Warm Theme.ZIP",
        &[("meta.json", THEME_META), ("theme.css", THEME_CSS)],
        1000,
    )?;
    let prepared = prepare_staging(&import_root, &staging_id, 1100, &mut |_| {})?;
    assert_eq!(prepared.candidates.len(), 1);
    assert_eq!(prepared.candidates[0].kind, ImportResourceKind::Theme);
    assert_eq!(prepared.candidates[0].original_name, "Warm Theme");
    assert_eq!(prepared.candidates[0].title.as_deref(), Some("暖色主题"));

    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
    let imported = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        &mut taken_themes,
        2000,
        &mut |_| {},
    )?;
    assert!(imported.plugins.is_empty());
    assert_eq!(imported.themes.len(), 1);
    assert_eq!(imported.themes[0].theme_name.as_str(), "warm-theme");
    assert!(
        workspace
            .join(".cogx")
            .join("themes")
            .join("warm-theme")
            .join("theme.css")
            .is_file()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：目录会话的一级子目录里是合法主题包时被识别为候选。
#[test]
fn directory_session_detects_theme_subdirectory() -> anyhow::Result<()> {
    let root = create_temp_root("import-theme-dir")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_directory_session(
        &import_root,
        "themes-bundle",
        &[
            ("warm-theme/meta.json", THEME_META),
            ("warm-theme/theme.css", THEME_CSS),
        ],
        1000,
    )?;
    let prepared = prepare_staging(&import_root, &staging_id, 1100, &mut |_| {})?;
    assert_eq!(prepared.candidates.len(), 1);
    assert_eq!(prepared.candidates[0].kind, ImportResourceKind::Theme);
    assert_eq!(prepared.candidates[0].original_name, "warm-theme");
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
    let imported = import_staging(
        &import_root,
        &workspace,
        &workspace_id,
        &staging_id,
        &mut taken,
        &mut taken_themes,
        2000,
        &mut |_| {},
    )?;
    assert_eq!(imported.themes.len(), 1);
    assert_eq!(imported.themes[0].theme_name.as_str(), "warm-theme");
    assert!(
        workspace
            .join(".cogx")
            .join("themes")
            .join("warm-theme")
            .join("meta.json")
            .is_file()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：meta.json 不合法的主题目录直接忽略，不生成候选；无其它候选时导入报未检测到资源。
#[test]
fn invalid_theme_directory_is_ignored() -> anyhow::Result<()> {
    let root = create_temp_root("import-theme-invalid")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_directory_session(
        &import_root,
        "bundle",
        &[
            ("broken-theme/meta.json", br#"{"title":"broken"}"#),
            ("broken-theme/theme.css", THEME_CSS),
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
        2000,
        &mut |_| {},
    );
    match result {
        Ok(_) => return Err(anyhow::anyhow!("invalid theme should not import")),
        Err(error) => assert!(error.to_string().contains("no plugin or theme detected")),
    }
    assert!(
        !workspace
            .join(".cogx")
            .join("themes")
            .join("broken-theme")
            .exists()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：同一主题二次导入按已有主题名追号，原有目录保持不变，历史分别记录最终名。
#[test]
fn theme_reimport_suffixes_conflicting_name() -> anyhow::Result<()> {
    let root = create_temp_root("import-theme-reimport")?;
    let import_root = root.join("import");
    let workspace = create_workspace_dir(&root)?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let staging_id = create_zip_session(
        &import_root,
        "warm-theme.zip",
        &[("meta.json", THEME_META), ("theme.css", THEME_CSS)],
        1000,
    )?;
    prepare_staging(&import_root, &staging_id, 1100, &mut |_| {})?;
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut taken_themes: BTreeSet<String> = BTreeSet::new();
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
    assert_eq!(first.themes[0].theme_name.as_str(), "warm-theme");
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
    assert_eq!(second.themes[0].theme_name.as_str(), "warm-theme-1");
    assert!(
        workspace
            .join(".cogx")
            .join("themes")
            .join("warm-theme-1")
            .join("meta.json")
            .is_file()
    );
    let meta = load_session_meta(&import_root, &staging_id)?;
    assert_eq!(meta.imports.len(), 2);
    assert_eq!(meta.imports[0].themes[0].theme_name.as_str(), "warm-theme");
    assert_eq!(
        meta.imports[1].themes[0].theme_name.as_str(),
        "warm-theme-1"
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
