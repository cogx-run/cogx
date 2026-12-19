//! 插件视图拼装：把扫描结果、收藏条目与运行状态合并成宿主前端看到的快照。

use std::collections::HashMap;

use cogx_core::contract::InstanceState;
use cogx_core::contract::PluginEntry;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginView;
use cogx_core::contract::WorkspaceId;
use cogx_core::plugin::ScannedPlugin;
use cogx_core::plugin_domain;

// 由扫描结果与收藏条目拼装插件视图。
pub(super) fn build_plugin_view(
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    entry: Option<&PluginEntry>,
    scanned: Option<&ScannedPlugin>,
    instances: &HashMap<String, InstanceState>,
) -> anyhow::Result<PluginView> {
    let source = match entry {
        Some(item) => item.source.clone(),
        None => plugin_id.source()?,
    };
    let plugin_name = match entry {
        Some(item) => item.plugin_name.clone(),
        None => plugin_id.plugin_name()?,
    };
    let domain = plugin_domain(&plugin_name, &source, workspace_id);
    let state = instances.get(&domain).copied();
    let installed = scanned.is_some();
    let favorited = entry.map(|item| item.favorited).unwrap_or(false);
    // 内置插件默认启用；普通插件需收藏且在清单中启用后才启用。
    let enabled = if source.is_built_in() {
        entry.map(|item| item.enabled).unwrap_or(true)
    } else {
        entry.map(|item| item.enabled).unwrap_or(false)
    };
    let auto_reload = entry.map(|item| item.auto_reload).unwrap_or(false);
    let title = match scanned {
        Some(plugin) => plugin.meta.title.clone(),
        None => plugin_name.as_str().to_string(),
    };
    let description = scanned
        .map(|plugin| plugin.meta.description.clone())
        .unwrap_or_default();
    let version = scanned
        .map(|plugin| plugin.meta.version.clone())
        .unwrap_or_else(|| "0.0.0".to_string());
    let icon = scanned.and_then(|plugin| plugin.meta.icon.clone());
    // Weblet 只支持独立窗口形态，视图中固定展示 solo。
    let default_mode = if scanned
        .map(|plugin| plugin.meta.weblet.is_some())
        .unwrap_or(false)
    {
        PluginMode::Solo
    } else {
        entry
            .and_then(|item| item.default_mode)
            .or_else(|| scanned.map(|plugin| plugin.meta.default_mode))
            .unwrap_or(PluginMode::Dock)
    };
    Ok(PluginView {
        plugin_id: plugin_id.clone(),
        source,
        plugin_name,
        title,
        description,
        version,
        icon,
        default_mode,
        installed,
        favorited,
        enabled,
        auto_reload,
        running: state.is_some(),
        state,
        domain,
    })
}
