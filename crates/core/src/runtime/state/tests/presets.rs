// 预设生命周期单元测试：关闭预设、独立预设窗销毁归属判定与能力令牌清理。

use super::create_state;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::PresetInput;
use crate::contract::PresetLayout;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::identity::HostCapability;
use crate::identity::WindowKind;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use cogx_fs as fs;
use std::path::Path;
use std::sync::Arc;

// 构造包含 alpha 插件与单个分屏预设的工作区运行时，返回（工作区、插件、预设短 ID）。
fn setup_preset_workspace(
    state: &CoreRuntime,
    root: &Path,
    preset_mode: PluginMode,
) -> anyhow::Result<(WorkspaceId, PluginId, crate::contract::PresetId)> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(workspace_dir.join(".cogx").join("plugins").join("alpha"))?;
    fs::write(
        workspace_dir
            .join(".cogx")
            .join("plugins")
            .join("alpha")
            .join("index.html"),
        "<!DOCTYPE html><html><body>alpha</body></html>",
    )?;
    let record = WorkspaceRecord {
        workspace_id: workspace_id.clone(),
        name: "demo".to_string(),
        path: workspace_dir.to_string_lossy().to_string(),
        last_opened_at: None,
    };
    let runtime = crate::runtime::workspace::WorkspaceRuntime::load(
        record,
        Arc::clone(&state.mount_sources),
        state.built_in_root.clone(),
    )?;
    {
        let mut workspaces = state.workspace.runtimes_mut();
        workspaces.insert(workspace_id.clone(), runtime);
    }
    // 工作区窗口令牌让工作区保持打开，避免最后一个插件实例结束后自动卸载运行时。
    state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    )?;
    let plugin_id = PluginId::parse("local.alpha")?;
    let preset = state.save_preset(
        &workspace_id,
        PresetInput {
            preset_id: None,
            name: "demo".to_string(),
            mode: preset_mode,
            layout: PresetLayout::Two,
            panel_slots: vec![Some(plugin_id.clone()), None],
            solo_slots: vec![],
        },
    )?;
    Ok((workspace_id, plugin_id, preset.preset_id))
}

// 登记一个工作区并写入预设，但不把工作区运行时留在内存中，模拟主窗未启动的场景。
fn setup_unopened_preset_workspace(
    state: &CoreRuntime,
    root: &Path,
    preset_mode: PluginMode,
) -> anyhow::Result<(WorkspaceId, crate::contract::PresetId)> {
    let workspace_dir = root.join("ws");
    let plugin_dir = workspace_dir.join(".cogx").join("plugins").join("alpha");
    fs::create_dir_all(&plugin_dir)?;
    fs::write(
        plugin_dir.join("index.html"),
        "<!DOCTYPE html><html><body>alpha</body></html>",
    )?;
    fs::write(
        workspace_dir.join(".cogx").join("plugins.json"),
        r#"[{"source":"local","plugin_name":"alpha","added":true,"enabled":true}]"#,
    )?;
    let view = state.register_workspace(workspace_dir.to_string_lossy().as_ref(), Some("demo"))?;
    let workspace_id = WorkspaceId::parse(view.workspace_id.as_str())?;
    assert!(!state.has_workspace_runtime(&workspace_id));
    let plugin_id = PluginId::parse("local.alpha")?;
    let preset = state.save_preset(
        &workspace_id,
        PresetInput {
            preset_id: None,
            name: "demo".to_string(),
            mode: preset_mode,
            layout: PresetLayout::Two,
            panel_slots: vec![Some(plugin_id), None],
            solo_slots: vec![],
        },
    )?;
    assert!(!state.has_workspace_runtime(&workspace_id));
    Ok((workspace_id, preset.preset_id))
}

// 覆盖：工作区主窗未启动时以 Solo 运行预设，只延迟加载运行时并打开独立预设窗，不唤醒主窗。
#[test]
fn solo_preset_without_workspace_runtime_does_not_open_workspace() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-preset-unopened-solo")?;
    let state = create_state(root.join("logs"))?;
    let (workspace_id, preset_id) =
        setup_unopened_preset_workspace(&state, &root, PluginMode::Solo)?;
    let view = state.run_preset_mode(&workspace_id, &preset_id, Some(PluginMode::Solo), &[])?;
    assert!(view.running);
    assert!(state.has_workspace_runtime(&workspace_id));
    assert!(!state.is_workspace_open(&workspace_id));
    let tokens = lock_recover(&state.tokens);
    assert!(
        tokens
            .find_capability(&workspace_id, &HostCapability::Preset(preset_id.clone()),)
            .is_some()
    );
    drop(tokens);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：工作区主窗未启动时以 Dock 运行预设，唤醒工作区主窗并加载运行时。
#[test]
fn dock_preset_without_workspace_runtime_opens_workspace() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-preset-unopened-dock")?;
    let state = create_state(root.join("logs"))?;
    let (workspace_id, preset_id) =
        setup_unopened_preset_workspace(&state, &root, PluginMode::Dock)?;
    let view = state.run_preset_mode(&workspace_id, &preset_id, Some(PluginMode::Dock), &[])?;
    assert!(view.running);
    assert!(state.has_workspace_runtime(&workspace_id));
    assert!(state.is_workspace_open(&workspace_id));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 登记一个归属预设的运行实例，用于验证销毁收尾是否误伤。
fn register_preset_plugin(
    state: &CoreRuntime,
    workspace_id: &WorkspaceId,
    preset_id: &crate::contract::PresetId,
    window_label: String,
) -> anyhow::Result<crate::identity::Token> {
    let registered = state.register_local_instance(
        workspace_id,
        &PluginName::parse("alpha")?,
        PluginMode::Dock,
        window_label,
    )?;
    {
        let mut tokens = lock_recover(&state.tokens);
        tokens.update_entry(&registered.token, |entry| {
            if let Some(plugin) = entry.as_plugin_mut() {
                plugin.preset_id = Some(preset_id.clone());
            }
        });
    }
    Ok(registered.token)
}

// 覆盖：关闭预设撤销预设能力、终止归属该预设的插件实例，并把预设视图标记为未运行。
#[test]
fn close_preset_revokes_capability_and_terminates_preset_plugins() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-preset-close")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(workspace_dir.join(".cogx").join("plugins").join("alpha"))?;
    fs::write(
        workspace_dir
            .join(".cogx")
            .join("plugins")
            .join("alpha")
            .join("index.html"),
        "<!DOCTYPE html><html><body>alpha</body></html>",
    )?;
    let record = WorkspaceRecord {
        workspace_id: workspace_id.clone(),
        name: "demo".to_string(),
        path: workspace_dir.to_string_lossy().to_string(),
        last_opened_at: None,
    };
    let runtime = crate::runtime::workspace::WorkspaceRuntime::load(
        record,
        Arc::clone(&state.mount_sources),
        state.built_in_root.clone(),
    )?;
    {
        let mut workspaces = state.workspace.runtimes_mut();
        workspaces.insert(workspace_id.clone(), runtime);
    }
    // 工作区窗口令牌让工作区保持打开，避免最后一个插件实例结束后自动卸载运行时。
    let _window_token = state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    )?;
    let plugin_id = PluginId::parse("local.alpha")?;
    let preset = state.save_preset(
        &workspace_id,
        PresetInput {
            preset_id: None,
            name: "demo".to_string(),
            mode: PluginMode::Dock,
            layout: PresetLayout::Two,
            panel_slots: vec![Some(plugin_id.clone()), None],
            solo_slots: vec![],
        },
    )?;
    state.ensure_preset_embedded_capability(&workspace_id, &preset.preset_id)?;
    let registered = state.register_local_instance(
        &workspace_id,
        &PluginName::parse("alpha")?,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
    )?;
    {
        let mut tokens = lock_recover(&state.tokens);
        tokens.update_entry(&registered.token, |entry| {
            if let Some(plugin) = entry.as_plugin_mut() {
                plugin.preset_id = Some(preset.preset_id.clone());
            }
        });
    }

    let closed = state.close_preset(&workspace_id, &preset.preset_id)?;
    assert!(!closed.running);
    assert!(closed.running_place.is_none());
    {
        let tokens = lock_recover(&state.tokens);
        assert!(tokens.find_plugin(&workspace_id, &plugin_id).is_none());
        assert!(
            tokens
                .find_capability(
                    &workspace_id,
                    &HostCapability::Preset(preset.preset_id.clone()),
                )
                .is_none()
        );
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：切换形态后旧独立预设窗销毁，不得撤销新能力、清除新实例的预设归属。
#[test]
fn stale_preset_window_destroyed_keeps_new_preset_state() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-preset-stale-window")?;
    let state = create_state(root.join("logs"))?;
    let (workspace_id, plugin_id, preset_id) =
        setup_preset_workspace(&state, &root, PluginMode::Solo)?;
    let old_label = crate::address::preset_window_label(&workspace_id, &preset_id);
    state.ensure_preset_window_token(&workspace_id, &preset_id)?;
    register_preset_plugin(&state, &workspace_id, &preset_id, old_label.clone())?;
    // 切到嵌入形态：关闭旧预设并建立新的嵌入能力与新实例。
    state.close_preset(&workspace_id, &preset_id)?;
    state.ensure_preset_embedded_capability(&workspace_id, &preset_id)?;
    register_preset_plugin(
        &state,
        &workspace_id,
        &preset_id,
        crate::address::workspace_label(&workspace_id),
    )?;

    let owned = state.handle_preset_window_destroyed(&workspace_id, &preset_id, &old_label);
    assert!(!owned);
    {
        let tokens = lock_recover(&state.tokens);
        let (_, entry) = tokens
            .find_capability(&workspace_id, &HostCapability::Preset(preset_id.clone()))
            .expect("embedded capability should survive stale destroy");
        assert!(entry.embedded());
        let (_, plugin) = tokens
            .find_plugin(&workspace_id, &plugin_id)
            .expect("new plugin instance should survive stale destroy");
        assert_eq!(plugin.preset_id(), Some(&preset_id));
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：当前独立预设窗正常销毁时清理窗内实例并撤销预设能力。
#[test]
fn current_preset_window_destroyed_cleans_instance_and_capability() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-preset-current-window")?;
    let state = create_state(root.join("logs"))?;
    let (workspace_id, plugin_id, preset_id) =
        setup_preset_workspace(&state, &root, PluginMode::Solo)?;
    let label = crate::address::preset_window_label(&workspace_id, &preset_id);
    state.ensure_preset_window_token(&workspace_id, &preset_id)?;
    register_preset_plugin(&state, &workspace_id, &preset_id, label.clone())?;

    let owned = state.handle_preset_window_destroyed(&workspace_id, &preset_id, &label);
    assert!(owned);
    let tokens = lock_recover(&state.tokens);
    assert!(tokens.find_plugin(&workspace_id, &plugin_id).is_none());
    assert!(
        tokens
            .find_capability(&workspace_id, &HostCapability::Preset(preset_id.clone()))
            .is_none()
    );
    drop(tokens);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
