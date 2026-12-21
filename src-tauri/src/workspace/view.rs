//! 插件视图拼装：把扫描结果、收藏条目与运行状态合并成宿主前端看到的快照。

use std::collections::HashMap;
use std::path::Path;

use cogx_core::contract::AuthRecord;
use cogx_core::contract::InstanceState;
use cogx_core::contract::PluginEntry;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginView;
use cogx_core::contract::PresetId;
use cogx_core::contract::WorkspaceId;
use cogx_core::plugin::ScannedPlugin;
use cogx_core::plugin_domain;

/// 运行中实例的视图快照：状态、实际形态与承载预设。
#[derive(Debug, Clone)]
pub(super) struct InstanceSnapshot {
    /// 生命周期状态。
    pub state: InstanceState,
    /// 实例当前实际形态。
    pub mode: Option<PluginMode>,
    /// 实例由哪个分屏预设启动。
    pub preset_id: Option<PresetId>,
}

/// 由扫描结果与收藏条目拼装插件视图。
///
/// 思路：收藏条目优先提供来源与名称，扫描结果补齐元数据、运行状态与图标，缺失代码时退化为待安装视图。
pub(super) fn build_plugin_view(
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    entry: Option<&PluginEntry>,
    scanned: Option<&ScannedPlugin>,
    instances: &HashMap<String, InstanceSnapshot>,
    workspace_root: &Path,
    auth: &AuthRecord,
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
    let instance = instances.get(&domain);
    let state = instance.map(|item| item.state);
    let running = state.is_some();
    let running_mode = instance.and_then(|item| item.mode);
    let running_preset_id = instance.and_then(|item| item.preset_id.clone());
    let installed = scanned.is_some();
    let is_weblet = scanned
        .map(|plugin| plugin.meta.weblet.is_some())
        .unwrap_or(false);
    let favorited = entry.map(|item| item.favorited).unwrap_or(false);
    // 内置插件默认启用；普通插件需收藏且在清单中启用后才启用。
    let enabled = if source.is_built_in() {
        entry.map(|item| item.enabled).unwrap_or(true)
    } else {
        entry.map(|item| item.enabled).unwrap_or(false)
    };
    let auto_reload = entry.map(|item| item.auto_reload).unwrap_or(false);
    let meta_navbar = scanned.map(|plugin| plugin.meta.navbar).unwrap_or(false);
    let navbar = if let Some(plugin) = scanned {
        plugin
            .meta
            .resolve_navbar_enabled(entry.and_then(|item| item.navbar))
    } else {
        entry.and_then(|item| item.navbar).unwrap_or(meta_navbar)
    };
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
    let icon_data_url = match (&icon, scanned) {
        (Some(path), Some(plugin)) => cogx_core::read_icon_data_url(&plugin.directory, path),
        _ => None,
    };
    let configurable = scanned
        .map(|plugin| {
            plugin
                .meta
                .config
                .as_object()
                .map(|object| !object.is_empty())
                .unwrap_or(false)
        })
        .unwrap_or(false);
    let open_with_workspace = entry.map(|item| item.open_with_workspace).unwrap_or(false);
    let authorized_network = !auth.network.is_empty();
    let authorized_workspace = !auth.workspace.read.is_empty() || !auth.workspace.write.is_empty();
    let disk_stats = cogx_core::scan_plugin_disk_stats(
        workspace_root,
        plugin_id,
        scanned.map(|plugin| plugin.directory.as_path()),
    )?;
    // Weblet 只支持独立窗口形态，视图中固定展示 solo。
    let default_mode = if is_weblet {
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
        icon_data_url,
        default_mode,
        is_weblet,
        navbar,
        configurable,
        open_with_workspace,
        authorized_network,
        authorized_workspace,
        code_bytes: disk_stats.code_bytes,
        data_bytes: disk_stats.data_bytes,
        installed,
        favorited,
        enabled,
        auto_reload,
        running,
        running_mode,
        running_preset_id,
        state,
        domain,
    })
}
