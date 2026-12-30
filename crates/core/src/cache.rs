//! 全局缓存管理：列出导入会话与程序启动器扫描缓存、统计缓存体积、按会话删除与清空缓存。
//!
//! 缓存目录不主动清除，所有删除都由控制中心手动触发；删除不影响已导入的工作区插件。

use cogx_fs as fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::contract::CacheListView;
use crate::contract::ImportHistoryPluginView;
use crate::contract::ImportHistoryThemeView;
use crate::contract::ImportHistoryView;
use crate::contract::ImportSessionView;
use crate::error::CogxError;
use crate::file::directory_stats;
use crate::import::UploadSessionMeta;
use crate::import::load_session_meta;
use crate::import::session_dir;
use crate::import::validate_staging_id;

/// 缓存清理结果：删除的会话/条目数量与释放字节数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheCleanOutcome {
    /// 删除的导入会话数量；清空缓存时为删除的顶层条目数。
    pub removed_sessions: u64,
    /// 实际释放的总字节数。
    pub freed_bytes: u64,
}

/// 汇总缓存根目录与分页导入会话：按最近更新时间倒序，并统计全量会话占用。
pub fn cache_report(
    cache_root: &Path,
    import_root: &Path,
    page: u64,
    page_size: u64,
) -> anyhow::Result<CacheListView> {
    cache_report_filtered(cache_root, import_root, page, page_size, None, None)
}

/// 带状态与关键字筛选的缓存会话列表；筛选后再分页，占用统计仍按全量会话计算。
pub fn cache_report_filtered(
    cache_root: &Path,
    import_root: &Path,
    page: u64,
    page_size: u64,
    status: Option<&str>,
    search: Option<&str>,
) -> anyhow::Result<CacheListView> {
    let mut sessions = list_import_sessions(import_root)?;
    sessions.sort_by(|left, right| {
        right
            .updated_at
            .cmp(&left.updated_at)
            .then_with(|| left.staging_id.cmp(&right.staging_id))
    });
    let mut total_bytes: u64 = 0;
    for session in &sessions {
        total_bytes = total_bytes.saturating_add(session.dir_bytes);
    }
    let launcher_cache = crate::launcher::launcher_cache_summary(&cache_root.join("launchers"));
    total_bytes = total_bytes.saturating_add(launcher_cache.size_bytes);
    let status_filter = status
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "all");
    let search_filter = search.map(str::trim).filter(|value| !value.is_empty());
    sessions.retain(|session| {
        if let Some(expected) = status_filter
            && session.status != expected
        {
            return false;
        }
        if let Some(keyword) = search_filter {
            let lowered = keyword.to_lowercase();
            let haystack = format!(
                "{} {} {} {}",
                session.source_name,
                session.staging_id,
                session.kind,
                session.error.as_deref().unwrap_or("")
            )
            .to_lowercase();
            if !haystack.contains(&lowered) {
                return false;
            }
        }
        true
    });
    let total = sessions.len() as u64;
    let page_size = page_size.clamp(1, 200);
    let page = page.max(1);
    let offset = page.saturating_sub(1).saturating_mul(page_size);
    let has_more = offset.saturating_add(page_size) < total;
    let page_sessions: Vec<ImportSessionView> = if offset >= total {
        Vec::new()
    } else {
        sessions
            .into_iter()
            .skip(offset as usize)
            .take(page_size as usize)
            .collect()
    };
    let cache_root_text = match cache_root.to_str() {
        Some(value) => value.to_string(),
        None => return Err(CogxError::internal("cache root is not valid UTF-8").into()),
    };
    Ok(CacheListView {
        cache_root: cache_root_text,
        sessions: page_sessions,
        total_bytes,
        launcher_cache,
        page,
        page_size,
        total,
        has_more,
    })
}

/// 扫描 `cache/import/` 下的全部会话；损坏的会话也保留一条记录供用户清理。
pub fn list_import_sessions(import_root: &Path) -> anyhow::Result<Vec<ImportSessionView>> {
    let entries = match fs::read_dir(import_root) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to list import cache directory: {error}"
            ))
            .into());
        }
    };
    let mut sessions: Vec<ImportSessionView> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let file_type = match entry.file_type() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !file_type.is_dir() {
            continue;
        }
        let Some(staging_id) = entry.file_name().to_str().map(|value| value.to_string()) else {
            continue;
        };
        if validate_staging_id(&staging_id).is_err() {
            continue;
        }
        let directory = entry.path();
        let (dir_bytes, _) = directory_stats(&directory)?;
        match load_session_meta(import_root, &staging_id) {
            Ok(meta) => sessions.push(session_view(&staging_id, &meta, dir_bytes)),
            Err(error) => sessions.push(corrupted_session_view(&staging_id, dir_bytes, &error)),
        }
    }
    Ok(sessions)
}

/// 按 staging_id 删除导入会话目录，返回删除数量与释放字节数。
///
/// 先逐个校验 staging_id，遇到非法值直接报错，不删除任何目录。
pub fn clean_import_sessions(
    import_root: &Path,
    staging_ids: &[String],
) -> anyhow::Result<CacheCleanOutcome> {
    for staging_id in staging_ids {
        validate_staging_id(staging_id)?;
    }
    let mut removed: u64 = 0;
    let mut freed: u64 = 0;
    for staging_id in staging_ids {
        let directory = session_dir(import_root, staging_id)?;
        if let Some(bytes) = remove_path_safely(&directory)? {
            removed = removed.saturating_add(1);
            freed = freed.saturating_add(bytes);
        }
    }
    Ok(CacheCleanOutcome {
        removed_sessions: removed,
        freed_bytes: freed,
    })
}

/// 清空整个缓存根目录下的全部条目（含导入会话）；目录本身保留。
pub fn clear_cache(cache_root: &Path) -> anyhow::Result<CacheCleanOutcome> {
    let entries = match fs::read_dir(cache_root) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(CacheCleanOutcome {
                removed_sessions: 0,
                freed_bytes: 0,
            });
        }
        Err(error) => {
            return Err(
                CogxError::internal(format!("failed to list cache directory: {error}")).into(),
            );
        }
    };
    let mut removed: u64 = 0;
    let mut freed: u64 = 0;
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let path = entry.path();
        if let Some(bytes) = remove_path_safely(&path)? {
            removed = removed.saturating_add(1);
            freed = freed.saturating_add(bytes);
        }
    }
    Ok(CacheCleanOutcome {
        removed_sessions: removed,
        freed_bytes: freed,
    })
}

// 把有效的会话记录转成前端视图。
fn session_view(staging_id: &str, meta: &UploadSessionMeta, dir_bytes: u64) -> ImportSessionView {
    let mut imports: Vec<ImportHistoryView> = Vec::new();
    for history in &meta.imports {
        let mut plugins: Vec<ImportHistoryPluginView> = Vec::new();
        for plugin in &history.plugins {
            plugins.push(ImportHistoryPluginView {
                source: plugin.source.clone(),
                plugin_name: plugin.plugin_name.clone(),
            });
        }
        let mut themes: Vec<ImportHistoryThemeView> = Vec::new();
        for theme in &history.themes {
            themes.push(ImportHistoryThemeView {
                source: theme.source.clone(),
                theme_name: theme.theme_name.clone(),
            });
        }
        imports.push(ImportHistoryView {
            workspace_id: history.workspace_id.clone(),
            imported_at: history.imported_at,
            plugins,
            themes,
        });
    }
    ImportSessionView {
        staging_id: staging_id.to_string(),
        kind: meta.kind.as_str().to_string(),
        source_name: meta.source_name.clone(),
        status: meta.status.as_str().to_string(),
        error: meta.error.clone(),
        size_bytes: meta.size_bytes,
        file_count: meta.file_count,
        dir_bytes,
        created_at: meta.created_at,
        updated_at: meta.updated_at,
        imports,
    }
}

// 构造损坏会话视图：保留目录体积以便用户清理。
fn corrupted_session_view(
    staging_id: &str,
    dir_bytes: u64,
    error: &anyhow::Error,
) -> ImportSessionView {
    ImportSessionView {
        staging_id: staging_id.to_string(),
        kind: "unknown".to_string(),
        source_name: staging_id.to_string(),
        status: "corrupted".to_string(),
        error: Some(error.to_string()),
        size_bytes: 0,
        file_count: 0,
        dir_bytes,
        created_at: 0,
        updated_at: 0,
        imports: Vec::new(),
    }
}

// 安全删除路径本身：不跟随符号链接；路径不存在返回 None，否则返回释放字节数。
fn remove_path_safely(path: &Path) -> anyhow::Result<Option<u64>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to inspect cache path {}: {error}",
                path.display()
            ))
            .into());
        }
    };
    if metadata.file_type().is_symlink() {
        fs::remove_file(path).map_err(|error| {
            CogxError::internal(format!("failed to remove cache symlink: {error}"))
        })?;
        return Ok(Some(0));
    }
    if metadata.is_dir() {
        let (bytes, _) = directory_stats(path)?;
        fs::remove_dir_all(path).map_err(|error| {
            CogxError::internal(format!("failed to remove cache directory: {error}"))
        })?;
        return Ok(Some(bytes));
    }
    let size = metadata.len();
    fs::remove_file(path)
        .map_err(|error| CogxError::internal(format!("failed to remove cache file: {error}")))?;
    Ok(Some(size))
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
