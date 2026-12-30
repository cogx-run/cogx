// 宿主插件 API：列表、详情、偏好设置、配置、打开关闭、克隆删除与源码入口。
// 导入相关方法拆在 `plugin/import.rs`。

use std::sync::Arc;

use cogx_core::contract::OkResult;
use cogx_core::contract::PluginCategoryCounts;
use cogx_core::contract::PluginCloneParams;
use cogx_core::contract::PluginConfigResult;
use cogx_core::contract::PluginConfigSaveParams;
use cogx_core::contract::PluginListParams;
use cogx_core::contract::PluginListResult;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginRestartParams;
use cogx_core::contract::PluginResult;
use cogx_core::contract::PluginRunParams;
use cogx_core::contract::PluginScopedParams;
use cogx_core::contract::PluginUpdateParams;
use cogx_core::contract::PluginView;
use cogx_core::contract::RemovedResult;
use cogx_core::contract::SortOrder;
use cogx_core::contract::SortRule;
use cogx_core::contract::apply_sort;
use cogx_core::contract::matches_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

pub(crate) mod import;
pub(crate) mod runtime;

// 计算插件在当前工作区的有效启用状态：内置插件默认启用，其余需已添加到工作区且启用。
fn effective_enabled(plugin: &PluginView) -> bool {
    if plugin.source.as_str() == "built-in" {
        return plugin
            .record
            .as_ref()
            .map(|entry| entry.enabled)
            .unwrap_or(true);
    }
    match &plugin.record {
        Some(entry) => entry.added && entry.enabled,
        None => false,
    }
}

// 插件列表排序使用的展示标题：优先元数据标题，缺失时回退插件名。
fn plugin_sort_title(plugin: &PluginView) -> &str {
    plugin
        .meta
        .as_ref()
        .map(|meta| meta.title.as_str())
        .unwrap_or(plugin.plugin_name.as_str())
}

// 插件分类：工作区私有 / 已添加到工作区 / 未添加到工作区。
fn plugin_category(plugin: &PluginView) -> &'static str {
    if plugin.source.is_local() {
        return "private";
    }
    let added = plugin
        .record
        .as_ref()
        .map(|entry| entry.added)
        .unwrap_or(false);
    if added { "added" } else { "not_added" }
}

/// 列出工作区插件资源：筛选、排序与分页在 Rust 端完成，同时返回全部插件来源供筛选使用。
pub(super) async fn handle_plugin_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginListParams = parse_params(params, "plugin.list")?;
    let mut plugins = state
        .core
        .call(move |core| core.list_plugins(&parsed.workspace_id))
        .await??;
    let mut sources: Vec<String> = Vec::new();
    for plugin in &plugins {
        let source = plugin.source.as_str().to_string();
        if !sources.contains(&source) {
            sources.push(source);
        }
    }
    sources.sort();
    if let Some(source) = parsed.source.as_deref() {
        let trimmed = source.trim();
        if !trimmed.is_empty() && trimmed != "all" {
            plugins.retain(|plugin| plugin.source.as_str() == trimmed);
        }
    }
    if let Some(enabled) = parsed.enabled {
        plugins.retain(|plugin| effective_enabled(plugin) == enabled);
    }
    if let Some(needle) = normalize_search(parsed.search.as_deref()) {
        plugins.retain(|plugin| {
            let mut fields: Vec<&str> = vec![
                plugin.plugin_id.as_str(),
                plugin.source.as_str(),
                plugin.plugin_name.as_str(),
            ];
            if let Some(meta) = &plugin.meta {
                fields.push(&meta.title);
                fields.push(&meta.description);
                fields.push(&meta.author);
                for keyword in &meta.keywords {
                    fields.push(keyword);
                }
            }
            matches_search(&fields, &needle)
        });
    }
    let mut category_counts = PluginCategoryCounts::default();
    for plugin in &plugins {
        match plugin_category(plugin) {
            "private" => category_counts.private += 1,
            "added" => category_counts.added += 1,
            _ => category_counts.not_added += 1,
        }
    }
    if let Some(category) = parsed.category.as_deref() {
        let trimmed = category.trim();
        if !trimmed.is_empty() && trimmed != "all" {
            plugins.retain(|plugin| plugin_category(plugin) == trimmed);
        }
    }
    let rules: [SortRule<PluginView>; 4] = [
        SortRule {
            keys: &["default"],
            default_order: SortOrder::Asc,
            compare: None,
        },
        SortRule {
            keys: &["name", "title"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| {
                plugin_sort_title(left)
                    .to_lowercase()
                    .cmp(&plugin_sort_title(right).to_lowercase())
                    .then_with(|| left.plugin_id.cmp(&right.plugin_id))
            }),
        },
        SortRule {
            keys: &["id"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| left.plugin_id.cmp(&right.plugin_id)),
        },
        SortRule {
            keys: &["source"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| {
                left.source
                    .as_str()
                    .cmp(right.source.as_str())
                    .then_with(|| left.plugin_id.cmp(&right.plugin_id))
            }),
        },
    ];
    apply_sort(
        &mut plugins,
        parsed.sort.as_deref(),
        parsed.order,
        &rules,
        "plugin",
    )?;
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_plugins, total, has_more) = paginate(plugins, window);
    result_value(PluginListResult {
        plugins: page_plugins,
        sources,
        category_counts,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    })
}

/// 读取插件详情：原始资源加说明书原文。
pub(super) async fn handle_plugin_detail(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.detail")?;
    let detail = state
        .core
        .call(move |core| core.plugin_detail(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    result_value(detail)
}

/// 合并更新插件状态与偏好：只处理传入的字段，返回最新插件资源。
pub(super) async fn handle_plugin_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginUpdateParams = parse_params(params, "plugin.update")?;
    let plugin = state
        .core
        .call(move |core| core.update_plugin(&parsed.workspace_id, &parsed.plugin_id, &parsed))
        .await??;
    result_value(PluginResult { plugin })
}

/// 按目标模式运行插件：Rust 统一处理首次启动、聚焦、形态切换与壁纸槽位轮转。
pub(super) async fn handle_plugin_run(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginRunParams = parse_params(params, "plugin.run")?;
    let monitors = if parsed.mode == Some(PluginMode::Wallpaper) {
        crate::platform::display::list_monitors(state.app_handle.as_ref())
    } else {
        Vec::new()
    };
    let workspace_id = parsed.workspace_id;
    let plugin_id = parsed.plugin_id;
    let mode = parsed.mode;
    let plugin = state
        .core
        .call(move |core| core.run_plugin_mode(&workspace_id, &plugin_id, mode, &monitors))
        .await??;
    result_value(PluginResult { plugin })
}

/// 按当前或指定形态彻底重启插件实例：关闭旧展示面、重读磁盘数据后重新启动。
pub(super) async fn handle_plugin_restart(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginRestartParams = parse_params(params, "plugin.restart")?;
    let monitors = if parsed.mode == Some(PluginMode::Wallpaper) {
        crate::platform::display::list_monitors(state.app_handle.as_ref())
    } else {
        Vec::new()
    };
    let workspace_id = parsed.workspace_id;
    let plugin_id = parsed.plugin_id;
    let mode = parsed.mode;
    let plugin = state
        .core
        .call(move |core| core.restart_plugin_mode(&workspace_id, &plugin_id, mode, &monitors))
        .await??;
    result_value(PluginResult { plugin })
}

/// 关闭插件实例，添加到工作区与启用状态保持不变。
pub(super) async fn handle_plugin_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.close")?;
    state
        .core
        .call(move |core| core.close_plugin(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    result_value(OkResult { ok: true })
}

/// 克隆插件为新的本地插件；内置插件拒绝克隆。
pub(super) async fn handle_plugin_clone(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginCloneParams = parse_params(params, "plugin.clone")?;
    let plugin = state
        .core
        .call(move |core| {
            core.clone_plugin(&parsed.workspace_id, &parsed.plugin_id, parsed.copy_data)
        })
        .await??;
    result_value(PluginResult { plugin })
}

/// 读取插件配置当前生效值；配置 schema 从插件详情的 meta.config 读取。
pub(super) async fn handle_plugin_get_config(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.config.get")?;
    let (config, _schema) = state
        .core
        .call(move |core| core.plugin_config(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    result_value(PluginConfigResult { config })
}

/// 保存插件配置：校验归一化、写盘并推送运行中实例。
pub(super) async fn handle_plugin_set_config(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginConfigSaveParams = parse_params(params, "plugin.config.save")?;
    let config = state
        .core
        .call(move |core| {
            core.save_plugin_config(&parsed.workspace_id, &parsed.plugin_id, &parsed.config)
        })
        .await??;
    result_value(PluginConfigResult { config })
}

/// 删除私有插件：快照源码后删除代码与清单，数据保留。
pub(super) async fn handle_plugin_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.delete")?;
    state
        .core
        .call(move |core| core.delete_plugin(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    result_value(RemovedResult { removed: true })
}

/// 在系统文件管理器中打开私有插件源码目录。
pub(super) async fn handle_plugin_open_source_dir(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.open_source_dir")?;
    let directory = state
        .core
        .call(move |core| core.plugin_source_directory(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    crate::platform::opener::open_directory(state.app_handle.as_ref(), &directory)?;
    result_value(OkResult { ok: true })
}
