//! 挂载源目录扫描：一次扫描得到插件、主题与 UI 摘要，供登记、重扫与列表实时刷新共用。

use std::path::Path;

use crate::contract::MountPluginView;
use crate::contract::MountThemeView;
use crate::contract::MountUiView;
use crate::contract::SourceId;
use crate::plugin::scan_plugins;
use crate::theme::scan_mount_themes;
use crate::ui::scan_mount_uis;

/// 单次挂载源扫描结果快照。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct MountScanSnapshot {
    /// 扫描到的插件摘要。
    pub plugins: Vec<MountPluginView>,
    /// 扫描到的主题摘要。
    pub themes: Vec<MountThemeView>,
    /// 扫描到的 UI 包摘要。
    pub uis: Vec<MountUiView>,
}

/// 目录路径最后一段作为默认名称；取不到时退回来源标识。
pub(super) fn default_mount_title(path_text: &str, source_id: &SourceId) -> String {
    let normalized = path_text.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    match trimmed.rsplit('/').next() {
        Some(last) if !last.is_empty() => last.to_string(),
        _ => source_id.as_str().to_string(),
    }
}

/// 名称非空用名称，空串时回退目录默认名称。
pub(super) fn mount_title_or_default(title: &str, path_text: &str, source_id: &SourceId) -> String {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        default_mount_title(path_text, source_id)
    } else {
        trimmed.to_string()
    }
}

/// 扫描挂载源目录：插件、主题与 UI 均读取元数据并转为摘要；不合规目录由各扫描器忽略。
///
/// 含 5 个页面入口的目录按 UI 包识别，不再重复计入插件列表。
pub(super) fn scan_mount_directory(
    directory: &Path,
    source_id: &SourceId,
) -> anyhow::Result<MountScanSnapshot> {
    let mut uis: Vec<MountUiView> = Vec::new();
    for ui in scan_mount_uis(directory, source_id.clone()) {
        uis.push(MountUiView {
            ui_name: ui.ui_name,
            title: ui.meta.title,
            version: ui.meta.version,
            description: ui.meta.description,
        });
    }
    uis.sort_by(|left, right| left.ui_name.cmp(&right.ui_name));
    let mut plugins = scan_mount_plugins(directory)?;
    plugins.retain(|plugin| !uis.iter().any(|ui| ui.ui_name == plugin.plugin_name));
    let mut themes: Vec<MountThemeView> = Vec::new();
    for theme in scan_mount_themes(directory, source_id.clone()) {
        themes.push(MountThemeView {
            theme_name: theme.theme_name,
            title: theme.meta.title,
            version: theme.meta.version,
            description: theme.meta.description,
        });
    }
    themes.sort_by(|left, right| left.theme_name.cmp(&right.theme_name));
    Ok(MountScanSnapshot {
        plugins,
        themes,
        uis,
    })
}

// 扫描挂载目录插件（0–1 级），只读取元数据并转为视图摘要；不合规目录由扫描器忽略。
fn scan_mount_plugins(directory: &Path) -> anyhow::Result<Vec<MountPluginView>> {
    let scanned = scan_plugins(directory)?;
    let mut plugins: Vec<MountPluginView> = Vec::new();
    for plugin in scanned {
        plugins.push(MountPluginView {
            plugin_name: plugin.plugin_name,
            title: plugin.meta.title,
            version: plugin.meta.version,
            description: plugin.meta.description,
        });
    }
    plugins.sort_by(|left, right| left.plugin_name.cmp(&right.plugin_name));
    Ok(plugins)
}
