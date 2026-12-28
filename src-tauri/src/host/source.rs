// 宿主挂载源 API：登记本地目录、列出/重扫/移除挂载源，并联动刷新已打开工作区。

use std::path::Path;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::MountSourceListResult;
use cogx_core::contract::MountSourceResult;
use cogx_core::contract::RemovedResult;
use cogx_core::contract::SortOrder;
use cogx_core::contract::SourceMountIdParams;
use cogx_core::contract::SourceMountListParams;
use cogx_core::contract::SourceMountRegisterParams;
use cogx_core::contract::SourceMountRenameParams;
use cogx_core::contract::contains_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use cogx_core::time::now_unix_ms;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出挂载源及其扫描到的插件：支持搜索、排序与分页。
pub(super) async fn handle_source_mount_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceMountListParams = parse_params(params, "source.mount.list")?;
    let mut sources = state.mount_sources().list();
    if let Some(needle) = normalize_search(parsed.search.as_deref()) {
        sources.retain(|source| {
            let mut haystack = format!(
                "{} {} {}",
                source.source_id.as_str(),
                source.title,
                source.path
            );
            for plugin in &source.plugins {
                haystack.push(' ');
                haystack.push_str(plugin.plugin_name.as_str());
                haystack.push(' ');
                haystack.push_str(&plugin.title);
            }
            for theme in &source.themes {
                haystack.push(' ');
                haystack.push_str(theme.theme_name.as_str());
                haystack.push(' ');
                haystack.push_str(&theme.title);
            }
            for ui in &source.uis {
                haystack.push(' ');
                haystack.push_str(ui.ui_name.as_str());
                haystack.push(' ');
                haystack.push_str(&ui.title);
            }
            contains_search(&haystack, &needle)
        });
    }
    let order = parsed.order.unwrap_or(SortOrder::Asc);
    let sort_key = parsed.sort.as_deref().unwrap_or("default");
    match sort_key {
        "default" | "id" => {
            sources.sort_by(|left, right| left.source_id.cmp(&right.source_id));
        }
        "name" => sources.sort_by(|left, right| {
            left.plugins
                .len()
                .cmp(&right.plugins.len())
                .then_with(|| left.source_id.as_str().cmp(right.source_id.as_str()))
        }),
        "updated" => sources.sort_by_key(|source| source.updated_at),
        other => {
            return Err(CogxError::invalid_argument(format!(
                "unsupported mount source sort: {other}"
            ))
            .into());
        }
    }
    if order == SortOrder::Desc && sort_key != "default" {
        sources.reverse();
    }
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
pub(super) async fn handle_source_mount_register(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceMountRegisterParams = parse_params(params, "source.mount.register")?;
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
pub(super) async fn handle_source_mount_rescan(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceMountIdParams = parse_params(params, "source.mount.rescan")?;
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
pub(super) async fn handle_source_mount_rename(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceMountRenameParams = parse_params(params, "source.mount.rename")?;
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
pub(super) async fn handle_source_mount_open_dir(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceMountIdParams = parse_params(params, "source.mount.open_dir")?;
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
pub(super) async fn handle_source_mount_remove(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceMountIdParams = parse_params(params, "source.mount.remove")?;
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
