//! 插件资源拼装：把扫描元数据与登记记录组合成宿主前端看到的原始资源。
//!
//! 有效开关、授权标记、运行状态与磁盘占用不在这里计算，统一由前端按需组合。

use crate::contract::PluginEntry;
use crate::contract::PluginId;
use crate::contract::PluginView;
use crate::contract::WorkspaceId;
use crate::plugin::ScannedPlugin;
use crate::plugin_domain;

/// 由扫描结果与登记记录拼装插件原始资源。
///
/// 思路：只保留扫描元数据、登记记录、图标数据与插件域，不做任何有效状态判断。
pub(super) fn build_plugin_view(
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    entry: Option<&PluginEntry>,
    scanned: Option<&ScannedPlugin>,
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
    let icon_data_url = match scanned.and_then(|plugin| plugin.meta.icon.as_deref()) {
        Some(path) => match scanned {
            Some(plugin) => crate::read_icon_data_url(&plugin.directory, path),
            None => None,
        },
        None => None,
    };
    Ok(PluginView {
        plugin_id: plugin_id.clone(),
        source,
        plugin_name,
        installed: scanned.is_some(),
        domain,
        icon_data_url,
        meta: scanned.map(|plugin| plugin.meta.clone()),
        record: entry.cloned(),
    })
}
