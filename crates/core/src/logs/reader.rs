use cogx_fs as fs;
use cogx_fs::OpenOptions;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use serde_json::Value;

use crate::contract::LogCleanupResult;
use crate::contract::LogEntryView;
use crate::contract::LogExportResult;
use crate::contract::LogQueryResult;
use crate::contract::PluginId;
use crate::contract::StartupPhaseView;
use crate::contract::WorkspaceId;
use crate::error::CogxError;

use super::LOG_DIR_EXPORTS;
use super::LogFilter;
use super::LogKind;
use super::sanitize_json_strings;

struct LogFile {
    path: PathBuf,
    date: String,
    kind: LogKind,
}

/// 日志筛选下拉选项：类型、级别、工作区、插件来源与分区。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogFilterOptions {
    /// 可用日志类型。
    pub log_types: Vec<String>,
    /// 可用日志级别。
    pub levels: Vec<String>,
    /// 出现过日志的工作区短 ID。
    pub workspace_ids: Vec<String>,
    /// 出现过日志的插件来源标识。
    pub sources: Vec<String>,
    /// 可用日志分区。
    pub partitions: Vec<String>,
}

/// 收集日志筛选项：扫描全部日志文件汇总出现过的取值。
pub fn collect_filter_options(root: &Path) -> anyhow::Result<LogFilterOptions> {
    let mut options = LogFilterOptions::default();
    let files = collect_log_files(root, None)?;
    for file in &files {
        let text = match fs::read_to_string(&file.path) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(_) => continue,
        };
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let Ok(record) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(entry) = record_to_entry(&record, file.kind) else {
                continue;
            };
            push_unique(&mut options.log_types, entry.log_type);
            push_unique(&mut options.levels, entry.level.to_ascii_lowercase());
            if let Some(workspace_id) = entry.workspace_id {
                push_unique(&mut options.workspace_ids, workspace_id);
            }
            if let Some(plugin_id) = entry.plugin_id
                && let Some(source) = plugin_id.split('.').next()
            {
                push_unique(&mut options.sources, source.to_string());
            }
            push_unique(&mut options.partitions, entry.partition);
        }
    }
    options.log_types.sort();
    options.levels.sort();
    options.workspace_ids.sort();
    options.sources.sort();
    options.partitions.sort();
    Ok(options)
}

// 向列表追加未出现过的字符串。
fn push_unique(items: &mut Vec<String>, value: String) {
    if !value.is_empty() && !items.contains(&value) {
        items.push(value);
    }
}

/// 按时间倒序分页读取匹配日志；`page` 从 1 开始，`page_size` 为每页条数。
pub fn read_entries(
    root: &Path,
    filter: &LogFilter,
    page: usize,
    page_size: usize,
) -> anyhow::Result<LogQueryResult> {
    let mut entries = collect_filtered_entries(root, filter)?;
    let total = entries.len() as u64;
    let page_size = page_size.max(1);
    let page = page.max(1);
    let offset = page.saturating_sub(1).saturating_mul(page_size);
    let has_more = offset.saturating_add(page_size) < entries.len();
    if offset >= entries.len() {
        return Ok(LogQueryResult {
            entries: Vec::new(),
            page: page as u64,
            page_size: page_size as u64,
            total,
            has_more: false,
        });
    }
    entries.drain(0..offset);
    entries.truncate(page_size);
    Ok(LogQueryResult {
        entries,
        page: page as u64,
        page_size: page_size as u64,
        total,
        has_more,
    })
}

/// 把当前筛选结果导出成 JSONL 文件，落在 `<logs>/exports/` 下并返回文件路径。
pub fn export_entries(
    root: &Path,
    filter: &LogFilter,
    now: SystemTime,
) -> anyhow::Result<LogExportResult> {
    let entries = collect_filtered_entries(root, filter)?;
    let export_dir = root.join(LOG_DIR_EXPORTS);
    fs::create_dir_all(&export_dir).map_err(|error| {
        CogxError::internal(format!("failed to create log export directory: {error}"))
    })?;
    let path = allocate_export_path(&export_dir, now);
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .map_err(|error| CogxError::internal(format!("failed to create log export: {error}")))?;
    let mut count: u64 = 0;
    let mut bytes: u64 = 0;
    for entry in &entries {
        let serialized = serde_json::to_string(&entry.raw)?;
        let mut payload = serialized;
        payload.push('\n');
        file.write_all(payload.as_bytes())
            .map_err(|error| CogxError::internal(format!("failed to write log export: {error}")))?;
        count = count.saturating_add(1);
        bytes = bytes.saturating_add(payload.len() as u64);
    }
    if let Err(error) = file.flush() {
        return Err(CogxError::internal(format!("failed to flush log export: {error}")).into());
    }
    let path_text = match path.to_str() {
        Some(value) => value.to_string(),
        None => return Err(CogxError::internal("log export path is not valid UTF-8").into()),
    };
    Ok(LogExportResult {
        path: path_text,
        count,
        bytes,
    })
}

// 读取全部匹配记录并按时间倒序排序；同一时间保持文件扫描顺序。
fn collect_filtered_entries(root: &Path, filter: &LogFilter) -> anyhow::Result<Vec<LogEntryView>> {
    let files = collect_log_files(root, filter.log_type)?;
    let mut entries: Vec<LogEntryView> = Vec::new();
    for file in &files {
        let text = match fs::read_to_string(&file.path) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to read log file {}: {error}",
                    file.path.display()
                ))
                .into());
            }
        };
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let Ok(record) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(entry) = record_to_entry(&record, file.kind) else {
                continue;
            };
            if !matches_filter(&entry, filter) {
                continue;
            }
            entries.push(entry);
        }
    }
    entries.sort_by(|left, right| right.time.cmp(&left.time));
    Ok(entries)
}

/// 按筛选条件逐条清理日志：匹配行删除，未匹配行与损坏行原样保留。
///
/// 返回清理条数、整文件删除数与释放字节数；部分命中时原文件按原顺序写回。
pub fn cleanup_logs(root: &Path, filter: &LogFilter) -> anyhow::Result<LogCleanupResult> {
    validate_optional_date(filter.from_date.as_deref())?;
    validate_optional_date(filter.to_date.as_deref())?;
    if let (Some(from), Some(to)) = (&filter.from_date, &filter.to_date)
        && from > to
    {
        return Err(CogxError::invalid_argument("log cleanup from_date is after to_date").into());
    }
    let files = collect_log_files(root, filter.log_type)?;
    let mut deleted_entries: u64 = 0;
    let mut deleted_files: u64 = 0;
    let mut freed_bytes: u64 = 0;
    for file in &files {
        let text = match fs::read_to_string(&file.path) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to read log file {}: {error}",
                    file.path.display()
                ))
                .into());
            }
        };
        let original_bytes = text.len() as u64;
        let mut kept: Vec<&str> = Vec::new();
        let mut removed_here: u64 = 0;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let keep = match serde_json::from_str::<Value>(line) {
                Ok(record) => match record_to_entry(&record, file.kind) {
                    Some(entry) => !matches_filter(&entry, filter),
                    None => true,
                },
                Err(_) => true,
            };
            if keep {
                kept.push(line);
            } else {
                removed_here = removed_here.saturating_add(1);
            }
        }
        if removed_here == 0 {
            continue;
        }
        deleted_entries = deleted_entries.saturating_add(removed_here);
        if kept.is_empty() {
            match fs::remove_file(&file.path) {
                Ok(()) => {
                    deleted_files = deleted_files.saturating_add(1);
                    freed_bytes = freed_bytes.saturating_add(original_bytes);
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(CogxError::internal(format!(
                        "failed to remove log file {}: {error}",
                        file.path.display()
                    ))
                    .into());
                }
            }
            continue;
        }
        let mut rewritten = kept.join("\n");
        rewritten.push('\n');
        let new_bytes = rewritten.len() as u64;
        fs::write(&file.path, rewritten.as_bytes()).map_err(|error| {
            CogxError::internal(format!(
                "failed to rewrite log file {}: {error}",
                file.path.display()
            ))
        })?;
        freed_bytes = freed_bytes.saturating_add(original_bytes.saturating_sub(new_bytes));
    }
    Ok(LogCleanupResult {
        deleted_entries,
        deleted_files,
        freed_bytes,
    })
}

/// 一次性读取工作区全部插件最近一次启动的各阶段耗时（按阶段顺序返回）。
///
/// 思路：从最新的 startup 日志倒序扫描，按插件用最新一条匹配记录确定本次启动的
/// `started_at` 批次，再只收集同批次的各阶段；旧日志缺少 `started_at` 时退回按阶段去重。
pub fn latest_startup_phases_by_plugin(
    root: &Path,
    workspace_id: &WorkspaceId,
) -> anyhow::Result<HashMap<PluginId, Vec<StartupPhaseView>>> {
    let files = collect_log_files(root, Some(LogKind::Startup))?;
    let mut phases_by_plugin: HashMap<PluginId, Vec<StartupPhaseView>> = HashMap::new();
    let mut resolved_batches: HashMap<PluginId, Option<i64>> = HashMap::new();
    for file in &files {
        let text = match fs::read_to_string(&file.path) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to read startup log {}: {error}",
                    file.path.display()
                ))
                .into());
            }
        };
        for line in text.lines().rev() {
            if line.trim().is_empty() {
                continue;
            }
            let Ok(record) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let record_workspace = json_string(&record, "workspace_id");
            if record_workspace.as_deref() != Some(workspace_id.as_str()) {
                continue;
            }
            let Some(record_plugin) = json_string(&record, "plugin_id") else {
                continue;
            };
            let Ok(plugin_id) = PluginId::parse(&record_plugin) else {
                continue;
            };
            let Some(phase) = json_string(&record, "phase") else {
                continue;
            };
            if !resolved_batches.contains_key(&plugin_id) {
                let started_at = record.get("started_at").and_then(Value::as_i64);
                resolved_batches.insert(plugin_id.clone(), started_at);
            }
            let batch_started_at = resolved_batches.get(&plugin_id).copied().flatten();
            if let Some(expected) = batch_started_at
                && record.get("started_at").and_then(Value::as_i64) != Some(expected)
            {
                continue;
            }
            let phases = phases_by_plugin.entry(plugin_id).or_default();
            if phases.iter().any(|item| item.phase == phase) {
                continue;
            }
            phases.push(StartupPhaseView {
                phase,
                elapsed_ms: record
                    .get("elapsed_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                level: json_string(&record, "level").unwrap_or_else(|| "info".to_string()),
                message: json_string(&record, "message"),
                time: json_string(&record, "time").unwrap_or_default(),
            });
        }
    }
    for phases in phases_by_plugin.values_mut() {
        phases.reverse();
    }
    Ok(phases_by_plugin)
}

/// 读取单个插件最近一次启动的各阶段耗时（按阶段顺序返回）。
pub fn latest_startup_phases(
    root: &Path,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> anyhow::Result<Vec<StartupPhaseView>> {
    let mut all = latest_startup_phases_by_plugin(root, workspace_id)?;
    Ok(all.remove(plugin_id).unwrap_or_default())
}

// 收集符合条件的日志文件并按日期倒序排列；忽略 exports/ 与非法文件名。
fn collect_log_files(root: &Path, log_type: Option<LogKind>) -> anyhow::Result<Vec<LogFile>> {
    let mut kinds: Vec<LogKind> = Vec::new();
    match log_type {
        Some(kind) => kinds.push(kind),
        None => {
            kinds.push(LogKind::System);
            kinds.push(LogKind::Startup);
            kinds.push(LogKind::Usage);
        }
    }
    let mut files: Vec<LogFile> = Vec::new();
    for kind in kinds {
        let directory = if kind.relative_dir().is_empty() {
            root.to_path_buf()
        } else {
            root.join(kind.relative_dir())
        };
        let entries = match fs::read_dir(&directory) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to list log directory {}: {error}",
                    directory.display()
                ))
                .into());
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(value) => value,
                Err(_) => continue,
            };
            let file_type = match entry.file_type() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if !file_type.is_file() {
                continue;
            }
            let Some(file_name) = entry.file_name().to_str().map(|value| value.to_string()) else {
                continue;
            };
            let Some(date) = file_name.strip_suffix(".jsonl") else {
                continue;
            };
            if !is_date_text(date) {
                continue;
            }
            files.push(LogFile {
                path: entry.path(),
                date: date.to_string(),
                kind,
            });
        }
    }
    files.sort_by(|left, right| {
        right
            .date
            .cmp(&left.date)
            .then_with(|| left.path.cmp(&right.path))
    });
    Ok(files)
}

// 把一条 JSONL 记录转成统一视图；非对象或缺少关键结构返回 None。
fn record_to_entry(record: &Value, fallback_kind: LogKind) -> Option<LogEntryView> {
    if !record.is_object() {
        return None;
    }
    // 读取时统一清洗所有字符串字段，保证旧日志导出同样脱敏。
    let mut raw = record.clone();
    sanitize_json_strings(&mut raw);
    let log_type = match json_string(&raw, "type") {
        Some(value) => value,
        None => fallback_kind.as_str().to_string(),
    };
    let mut event = json_string(&raw, "event");
    if event.is_none() {
        event = json_string(&raw, "phase");
    }
    let message = json_string(&raw, "message");
    let partition = derive_partition(event.as_deref());
    Some(LogEntryView {
        time: json_string(&raw, "time").unwrap_or_default(),
        level: json_string(&raw, "level").unwrap_or_else(|| "info".to_string()),
        log_type,
        workspace_id: json_string(&raw, "workspace_id"),
        plugin_id: json_string(&raw, "plugin_id"),
        partition,
        event,
        result: json_string(&raw, "result"),
        message,
        elapsed_ms: raw.get("elapsed_ms").and_then(Value::as_u64),
        raw,
    })
}

// 按事件名前缀推导日志分区：窗口、Web 服务、插件与 Core。
fn derive_partition(event: Option<&str>) -> String {
    let Some(event) = event else {
        return "core".to_string();
    };
    let prefix = event.split('.').next().unwrap_or("");
    match prefix {
        "window" | "dialog" | "renderer" | "solo" | "dock" => "window",
        "connection" | "server" | "http" | "ws" | "fetch" | "route" | "router" | "web" => "web",
        "plugin" | "weblet" => "plugin",
        _ => "core",
    }
    .to_string()
}

// 判断一条日志是否满足筛选条件。
fn matches_filter(entry: &LogEntryView, filter: &LogFilter) -> bool {
    if let Some(kind) = filter.log_type
        && entry.log_type != kind.as_str()
    {
        return false;
    }
    if !filter.levels.is_empty() {
        let mut matched = false;
        for level in &filter.levels {
            if entry.level.eq_ignore_ascii_case(level) {
                matched = true;
                break;
            }
        }
        if !matched {
            return false;
        }
    }
    if let Some(workspace_id) = &filter.workspace_id
        && entry.workspace_id.as_deref() != Some(workspace_id.as_str())
    {
        return false;
    }
    if let Some(plugin_id) = &filter.plugin_id
        && entry.plugin_id.as_deref() != Some(plugin_id.as_str())
    {
        return false;
    }
    if let Some(partition) = &filter.partition
        && entry.partition != partition.as_str()
    {
        return false;
    }
    if let Some(source) = &filter.source {
        let matched = entry
            .plugin_id
            .as_deref()
            .and_then(|value| value.split('.').next())
            .map(|prefix| prefix == source.as_str())
            .unwrap_or(false);
        if !matched {
            return false;
        }
    }
    if let Some(needle) = &filter.plugin_search {
        let needle = needle.to_lowercase();
        let plugin_hit = entry
            .plugin_id
            .as_deref()
            .map(|value| value.to_lowercase().contains(&needle))
            .unwrap_or(false);
        let message_hit = entry
            .message
            .as_deref()
            .map(|value| value.to_lowercase().contains(&needle))
            .unwrap_or(false);
        if !plugin_hit && !message_hit {
            return false;
        }
    }
    if filter.from_date.is_some() || filter.to_date.is_some() {
        let date = entry.time.get(0..10).unwrap_or("");
        if let Some(from) = &filter.from_date
            && date < from.as_str()
        {
            return false;
        }
        if let Some(to) = &filter.to_date
            && date > to.as_str()
        {
            return false;
        }
    }
    true
}

// 从 JSON 对象取字符串字段；缺失或类型不符返回 None。
fn json_string(record: &Value, key: &str) -> Option<String> {
    let value = record.get(key)?;
    let text = value.as_str()?;
    Some(text.to_string())
}

// 校验日期文本是否为 YYYY-MM-DD 且月日在合法范围。
fn is_date_text(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 {
        return false;
    }
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    for index in [0usize, 1, 2, 3, 5, 6, 8, 9] {
        if !bytes[index].is_ascii_digit() {
            return false;
        }
    }
    let month = match value[5..7].parse::<u32>() {
        Ok(number) => number,
        Err(_) => return false,
    };
    let day = match value[8..10].parse::<u32>() {
        Ok(number) => number,
        Err(_) => return false,
    };
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

// 校验可选的清理日期参数；格式非法直接参数错误。
fn validate_optional_date(value: Option<&str>) -> anyhow::Result<()> {
    let Some(text) = value else {
        return Ok(());
    };
    if !is_date_text(text) {
        return Err(CogxError::invalid_argument(format!(
            "invalid log date: {text}; expected YYYY-MM-DD"
        ))
        .into());
    }
    Ok(())
}

// 生成不冲突的导出文件路径：export-YYYYMMDD-HHMMSS-mmm.jsonl，冲突时追号。
fn allocate_export_path(directory: &Path, now: SystemTime) -> PathBuf {
    let millis = match now.duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_millis(),
        Err(_) => 0,
    };
    let base = format!("export-{millis}.jsonl");
    let mut candidate = directory.join(&base);
    let mut suffix: u32 = 1;
    while candidate.exists() {
        candidate = directory.join(format!("export-{millis}-{suffix}.jsonl"));
        suffix = suffix.saturating_add(1);
    }
    candidate
}
