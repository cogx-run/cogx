// 主题运行时单元测试：覆盖克隆追号避让非法同名目录等边界。

use super::create_state;
use cogx_fs as fs;

// 覆盖：工作区里已有同名但非法的主题目录时，克隆按占用追号而不是覆盖已有目录。
#[test]
fn clone_theme_skips_occupied_invalid_directory() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-theme-clone")?;
    let state = create_state(root.join("logs"))?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(&workspace_dir)?;
    let workspace = state.register_workspace(
        workspace_dir.to_string_lossy().as_ref(),
        Some("demo"),
        false,
    )?;
    // 在全局主题根放一个可克隆主题；全局根由 settings.json 所在目录推导。
    let global_theme = root.join("logs").join("themes").join("official.demo");
    fs::create_dir_all(&global_theme)?;
    fs::write(
        global_theme.join("meta.json"),
        r#"{"title":"演示主题","ui":["*"],"style":{"common":["common.css"]}}"#,
    )?;
    fs::write(
        global_theme.join("common.css"),
        ":root { --background: #fff; }",
    )?;
    // 工作区已有同名非法目录（缺少 meta.json），模拟历史残留或手写目录。
    let occupied = workspace_dir.join(".cogx").join("themes").join("demo");
    fs::create_dir_all(&occupied)?;
    fs::write(occupied.join("junk.txt"), "keep")?;

    let cloned = state.clone_theme(&workspace.workspace_id, "official.demo")?;
    assert_eq!(cloned.theme_id, "local.demo-1");
    assert_eq!(fs::read_to_string(occupied.join("junk.txt"))?, "keep");
    assert!(
        workspace_dir
            .join(".cogx")
            .join("themes")
            .join("demo-1")
            .join("meta.json")
            .is_file()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：挂载源目录里的主题按来源标识出现在主题列表、可选为控制中心主题且不可删除。
#[test]
fn mount_source_themes_are_listed_selectable_and_read_only() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-theme-mount")?;
    let state = create_state(root.join("logs"))?;
    let mount_dir = root.join("mount");
    let theme_dir = mount_dir.join("mounted-demo");
    fs::create_dir_all(&theme_dir)?;
    fs::write(
        theme_dir.join("meta.json"),
        r#"{"title":"挂载主题","ui":["*"],"style":{"common":["common.css"]}}"#,
    )?;
    fs::write(
        theme_dir.join("common.css"),
        ":root { --background: #fff; }",
    )?;
    let view = state.mount_sources.register(&mount_dir, 1000)?;
    let theme_id = format!("{}.mounted-demo", view.source_id.as_str());
    let themes = state.list_themes(None)?;
    assert!(themes.iter().any(|theme| theme.theme_id == theme_id));
    state.select_theme(None, &theme_id)?;
    assert!(state.delete_theme(None, &theme_id).is_err());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
