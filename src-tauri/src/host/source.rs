// 宿主挂载源 API：登记本地目录、列出/重扫/移除挂载源，并联动刷新已打开工作区。

use std::path::Path;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::MountSourceListResult;
use cogx_core::contract::MountSourceResult;
use cogx_core::contract::MountSourceView;
use cogx_core::contract::RemovedResult;
use cogx_core::contract::SortOrder;
use cogx_core::contract::SortRule;
use cogx_core::contract::SourceIdParams;
use cogx_core::contract::SourceListParams;
use cogx_core::contract::SourceRegisterParams;
use cogx_core::contract::SourceRenameParams;
use cogx_core::contract::apply_sort;
use cogx_core::contract::matches_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use cogx_core::time::now_unix_ms;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出挂载源及其扫描到的插件：支持搜索、排序与分页。
pub(super) async fn handle_source_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceListParams = parse_params(params, "source.list")?;
    let mut sources = state.mount_sources().list();
    if let Some(needle) = normalize_search(parsed.search.as_deref()) {
        sources.retain(|source| {
            let mut fields: Vec<&str> = vec![
                source.source_id.as_str(),
                source.title.as_str(),
                source.path.as_str(),
            ];
            for plugin in &source.plugins {
                fields.push(plugin.plugin_name.as_str());
                fields.push(plugin.title.as_str());
            }
            for theme in &source.themes {
                fields.push(theme.theme_name.as_str());
                fields.push(theme.title.as_str());
            }
            for ui in &source.uis {
                fields.push(ui.ui_name.as_str());
                fields.push(ui.title.as_str());
            }
            matches_search(&fields, &needle)
        });
    }
    let rules: [SortRule<MountSourceView>; 3] = [
        SortRule {
            keys: &["default", "id"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| left.source_id.cmp(&right.source_id)),
        },
        SortRule {
            keys: &["name"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| {
                left.plugins
                    .len()
                    .cmp(&right.plugins.len())
                    .then_with(|| left.source_id.as_str().cmp(right.source_id.as_str()))
            }),
        },
        SortRule {
            keys: &["updated"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| left.updated_at.cmp(&right.updated_at)),
        },
    ];
    apply_sort(
        &mut sources,
        parsed.sort.as_deref(),
        parsed.order,
        &rules,
        "mount source",
    )?;
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_sources, total, has_more) = paginate(sources, window);
    result_value(MountSourceListResult {
        sources: page_sources,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    })
}

/// 登记本地目录为挂载源：原路径扫描，不写入挂载目录。
pub(super) async fn handle_source_register(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceRegisterParams = parse_params(params, "source.register")?;
    let trimmed = parsed.path.trim().to_string();
    if trimmed.is_empty() {
        return Err(cogx_core::CogxError::invalid_argument("mount path must not be empty").into());
    }
    let source = state
        .core
        .call(move |core| {
            let source = core
                .mount_sources()
                .register(Path::new(&trimmed), now_unix_ms())?;
            core.rescan_open_workspaces();
            Ok::<_, anyhow::Error>(source)
        })
        .await??;
    state.logger().log_system(
        "info",
        None,
        None,
        "source.mount",
        "REGISTERED",
        Some(
            format!(
                "source={} path={} plugins={}",
                source.source_id.as_str(),
                source.path,
                source.plugins.len()
            )
            .as_str(),
        ),
    );
    result_value(MountSourceResult { source })
}

/// 重新扫描指定挂载源并刷新工作区插件列表。
pub(super) async fn handle_source_rescan(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceIdParams = parse_params(params, "source.rescan")?;
    let source_id = parsed.source_id;
    let source = state
        .core
        .call(move |core| {
            let source = core.mount_sources().rescan(&source_id, now_unix_ms())?;
            core.rescan_open_workspaces();
            Ok::<_, anyhow::Error>(source)
        })
        .await??;
    state.logger().log_system(
        "info",
        None,
        None,
        "source.mount",
        "RESCANNED",
        Some(
            format!(
                "source={} plugins={}",
                source.source_id.as_str(),
                source.plugins.len()
            )
            .as_str(),
        ),
    );
    result_value(MountSourceResult { source })
}

/// 修改挂载源名称：只更新登记文件中的 title 字段，不重新扫描目录。
pub(super) async fn handle_source_rename(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceRenameParams = parse_params(params, "source.rename")?;
    let source_id = parsed.source_id;
    let title = parsed.title;
    let source = state
        .core
        .call(move |core| core.mount_sources().rename(&source_id, &title))
        .await??;
    state.logger().log_system(
        "info",
        None,
        None,
        "source.mount",
        "RENAMED",
        Some(
            format!(
                "source={} title={}",
                source.source_id.as_str(),
                source.title
            )
            .as_str(),
        ),
    );
    result_value(MountSourceResult { source })
}

/// 在系统文件管理器中打开挂载源目录。
pub(super) async fn handle_source_open_dir(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceIdParams = parse_params(params, "source.open_dir")?;
    let source_id = parsed.source_id;
    let sources = state.mount_sources().list();
    let source = sources
        .iter()
        .find(|item| item.source_id == source_id)
        .ok_or_else(|| CogxError::not_found("mount source not found"))?;
    crate::platform::opener::open_directory(state.app_handle.as_ref(), Path::new(&source.path))?;
    result_value(cogx_core::contract::OkResult { ok: true })
}

/// 移除挂载源登记：只删登记并结束该来源的运行实例，不动挂载目录与工作区数据。
pub(super) async fn handle_source_remove(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceIdParams = parse_params(params, "source.remove")?;
    let source_id_text = parsed.source_id.as_str().to_string();
    let source_id = parsed.source_id;
    let removed = state
        .core
        .call(move |core| {
            let removed = core.mount_sources().remove(&source_id)?;
            if removed {
                core.terminate_instances_for_source(&source_id);
                core.rescan_open_workspaces();
            }
            Ok::<_, anyhow::Error>(removed)
        })
        .await??;
    if removed {
        state.logger().log_system(
            "info",
            None,
            None,
            "source.mount",
            "REMOVED",
            Some(format!("source={source_id_text}").as_str()),
        );
    }
    result_value(RemovedResult { removed })
}
