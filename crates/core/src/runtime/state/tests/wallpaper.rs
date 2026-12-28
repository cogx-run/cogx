// 壁纸镜像核心模型单测：配置持久化、跨工作区显示器归属与视图拼装。

use super::create_state;
use crate::contract::WallpaperMonitor;
use crate::read_workspace_meta;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

// 创建带演示插件的工作区目录与登记。
fn register_workspace_with_plugin(
    state: &crate::runtime::state::CoreRuntime,
    root: &Path,
    name: &str,
) -> anyhow::Result<crate::contract::WorkspaceId> {
    let workspace_dir: PathBuf = root.join(name);
    let plugin_dir = workspace_dir.join(".cogx").join("plugins").join("demo");
    fs::create_dir_all(&plugin_dir)?;
    fs::write(
        plugin_dir.join("index.html"),
        "<!DOCTYPE html><html><body>demo</body></html>",
    )?;
    fs::write(
        workspace_dir.join(".cogx").join("plugins.json"),
        r#"[{"source":"local","plugin_name":"demo","favorited":true,"enabled":true}]"#,
    )?;
    let view =
        state.register_workspace(workspace_dir.to_string_lossy().as_ref(), Some(name), false)?;
    Ok(view.workspace_id)
}

// 覆盖：壁纸配置按显示器保存，缩放比例与插件可更新，列表按当前工作区与所有权返回。
#[test]
fn persists_wallpaper_config_and_switches_display_owner() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-wallpaper-config")?;
    let state = create_state(root.join("logs"))?;
    let workspace_a = register_workspace_with_plugin(&state, &root, "alpha")?;
    let workspace_b = register_workspace_with_plugin(&state, &root, "beta")?;
    let display_id = "display1-1920x1080";
    state.set_wallpaper_config(&workspace_a, display_id, Some("local.demo"), Some(125))?;
    let meta_a = read_workspace_meta(&root.join("alpha"));
    let config = meta_a
        .preferences
        .wallpapers
        .iter()
        .find(|item| item.display_id == display_id)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("wallpaper config missing"))?;
    assert_eq!(config.plugin_id, "local.demo");
    assert_eq!(config.scale_percent, 125);
    assert!(!config.running);

    let monitor = WallpaperMonitor {
        display_id: display_id.to_string(),
        name: "DISPLAY1".to_string(),
        primary: true,
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        scale_factor: 1.0,
    };
    let displays_a = state.wallpaper_displays(&workspace_a, std::slice::from_ref(&monitor))?;
    assert_eq!(displays_a.len(), 1);
    assert_eq!(displays_a[0].plugin_id.as_deref(), Some("local.demo"));
    assert_eq!(displays_a[0].scale_percent, 125);
    assert!(!displays_a[0].running);
    assert_eq!(
        displays_a[0].owner_workspace_id.as_deref(),
        Some(workspace_a.as_str())
    );

    // 另一个工作区设置同一显示器：旧工作区配置被清空，由新工作区接管。
    state.set_wallpaper_config(&workspace_b, display_id, Some("local.demo"), Some(100))?;
    let meta_a = read_workspace_meta(&root.join("alpha"));
    assert!(
        meta_a
            .preferences
            .wallpapers
            .iter()
            .all(|item| item.display_id != display_id)
    );
    let displays_b = state.wallpaper_displays(&workspace_b, std::slice::from_ref(&monitor))?;
    assert_eq!(displays_b[0].plugin_id.as_deref(), Some("local.demo"));
    assert_eq!(displays_b[0].scale_percent, 100);
    let displays_a_after =
        state.wallpaper_displays(&workspace_a, std::slice::from_ref(&monitor))?;
    assert_eq!(displays_a_after[0].plugin_id, None);
    assert_eq!(
        displays_a_after[0].owner_workspace_id.as_deref(),
        Some(workspace_b.as_str())
    );

    // 清空插件选择会移除当前工作区的该显示器配置。
    state.set_wallpaper_config(&workspace_b, display_id, Some(""), None)?;
    let meta_b = read_workspace_meta(&root.join("beta"));
    assert!(
        meta_b
            .preferences
            .wallpapers
            .iter()
            .all(|item| item.display_id != display_id)
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：插件不可用或 Weblet 插件不能选为壁纸，非法缩放比例被拒绝。
#[test]
fn rejects_invalid_wallpaper_plugin_and_scale() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-wallpaper-invalid")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = register_workspace_with_plugin(&state, &root, "alpha")?;
    assert!(
        state
            .set_wallpaper_config(&workspace_id, "bad!!", Some("local.demo"), None)
            .is_err()
    );
    assert!(
        state
            .set_wallpaper_config(
                &workspace_id,
                "display1-1920x1080",
                Some("local.demo"),
                Some(5)
            )
            .is_err()
    );
    assert!(
        state
            .set_wallpaper_config(
                &workspace_id,
                "display1-1920x1080",
                Some("local.missing"),
                None
            )
            .is_err()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
