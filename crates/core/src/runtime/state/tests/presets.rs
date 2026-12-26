// 预设生命周期单元测试：关闭预设撤销能力令牌、终止归属实例并返回未运行视图。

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
use cogx_fs as fs;
use std::sync::Arc;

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
        open_on_startup: false,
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
