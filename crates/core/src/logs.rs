//! 全局日志线路：三路 JSONL（根审计/系统、startup、usage）的写入、读取、筛选、导出与清理。
//!
//! 写入由独立写线程完成（`writer` 子模块），读、导出与清理按日分卷、时间倒序处理。

mod redact;
mod writer;

pub use redact::sanitize_log_text;
pub use writer::JsonlLogger;
pub use writer::flush_root;

use std::fs;
use std::fs::OpenOptions;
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

/// 启动耗时子目录名。
pub const LOG_DIR_STARTUP: &str = "startup";
/// 占用快照子目录名。
pub const LOG_DIR_USAGE: &str = "usage";
/// 导出文件子目录名；不参与日志扫描与清理。
pub const LOG_DIR_EXPORTS: &str = "exports";

/// 日志类型：系统/审计、启动耗时、占用快照。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    System,
    Startup,
    Usage,
}

impl LogKind {
    /// 解析日志类型文本；未知值返回参数错误。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        match value {
            "system" => Ok(Self::System),
            "startup" => Ok(Self::Startup),
            "usage" => Ok(Self::Usage),
            other => {
                Err(CogxError::invalid_argument(format!("unsupported log type: {other}")).into())
            }
        }
    }

    /// 稳定文本名，同时作为日志记录 `type` 字段。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Startup => "startup",
            Self::Usage => "usage",
        }
    }

    // 日志目录相对根目录的路径；系统日志直接位于根目录。
    fn relative_dir(&self) -> &'static str {
        match self {
            Self::System => "",
            Self::Startup => LOG_DIR_STARTUP,
            Self::Usage => LOG_DIR_USAGE,
        }
    }
}

/// 日志查询与导出的筛选条件。
#[derive(Debug, Clone, Default)]
pub struct LogFilter {
    /// 日志类型；为空表示三路一起查。
    pub log_type: Option<LogKind>,
    /// 级别集合（小写比较）；为空表示不过滤级别。
    pub levels: Vec<String>,
    /// 只保留指定工作区；为空表示不过滤。
    pub workspace_id: Option<String>,
    /// 只保留指定插件；为空表示不过滤。
    pub plugin_id: Option<String>,
}

/// 日志清理条件：按日期范围删除。
#[derive(Debug, Clone, Default)]
pub struct LogCleanupFilter {
    /// 只清理指定类型；为空表示三路一起清理。
    pub log_type: Option<LogKind>,
    /// 删除该日期之前的日志（不含当日）。
    pub before_date: Option<String>,
    /// 起始日期（含当日）。
    pub from_date: Option<String>,
    /// 结束日期（含当日）。
    pub to_date: Option<String>,
}

struct LogFile {
    path: PathBuf,
    date: String,
    kind: LogKind,
}

/// 按时间倒序读取匹配日志；`offset` 为跳过的匹配条数，`limit` 为本次最多条数。
pub fn read_entries(
    root: &Path,
    filter: &LogFilter,
    offset: usize,
    limit: usize,
) -> anyhow::Result<LogQueryResult> {
    let mut entries = collect_filtered_entries(root, filter)?;
    if offset >= entries.len() {
        return Ok(LogQueryResult {
            entries: Vec::new(),
            has_more: false,
        });
    }
    if offset > 0 {
        entries.drain(0..offset);
    }
    let mut has_more = false;
    if limit > 0 && entries.len() > limit {
        entries.truncate(limit);
        has_more = true;
    }
    Ok(LogQueryResult { entries, has_more })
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

/// 按日期范围与类型删除日志文件，返回删除文件数与释放字节数。
pub fn cleanup_logs(root: &Path, filter: &LogCleanupFilter) -> anyhow::Result<LogCleanupResult> {
    validate_optional_date(filter.before_date.as_deref())?;
    validate_optional_date(filter.from_date.as_deref())?;
    validate_optional_date(filter.to_date.as_deref())?;
    if filter.before_date.is_none() && filter.from_date.is_none() && filter.to_date.is_none() {
        return Err(CogxError::invalid_argument("log cleanup requires a date range").into());
    }
    if let (Some(from), Some(to)) = (&filter.from_date, &filter.to_date)
        && from > to
    {
        return Err(CogxError::invalid_argument("log cleanup from_date is after to_date").into());
    }
    let files = collect_log_files(root, filter.log_type)?;
    let mut deleted_files: u64 = 0;
    let mut freed_bytes: u64 = 0;
    for file in &files {
        if !date_in_cleanup_range(&file.date, filter) {
            continue;
        }
        let size = match fs::metadata(&file.path) {
            Ok(metadata) => metadata.len(),
            Err(_) => 0,
        };
        match fs::remove_file(&file.path) {
            Ok(()) => {
                deleted_files = deleted_files.saturating_add(1);
                freed_bytes = freed_bytes.saturating_add(size);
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
    }
    Ok(LogCleanupResult {
        deleted_files,
        freed_bytes,
    })
}

/// 读取插件最近一次启动的各阶段耗时（按阶段顺序返回）。
///
/// 思路：从最新的 startup 日志倒序扫描，先用最新一条匹配记录确定本次启动的 `started_at` 批次，
/// 再只收集同批次的各阶段；旧日志缺少 `started_at` 时退回按阶段去重。
pub fn latest_startup_phases(
    root: &Path,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> anyhow::Result<Vec<StartupPhaseView>> {
    let files = collect_log_files(root, Some(LogKind::Startup))?;
    let mut phases: Vec<StartupPhaseView> = Vec::new();
    let mut batch_resolved = false;
    let mut batch_started_at: Option<i64> = None;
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
            let record_plugin = json_string(&record, "plugin_id");
            if record_workspace.as_deref() != Some(workspace_id.as_str()) {
                continue;
            }
            if record_plugin.as_deref() != Some(plugin_id.as_str()) {
                continue;
            }
            let Some(phase) = json_string(&record, "phase") else {
                continue;
            };
            if !batch_resolved {
                batch_resolved = true;
                batch_started_at = record.get("started_at").and_then(Value::as_i64);
            }
            if let Some(expected) = batch_started_at
                && record.get("started_at").and_then(Value::as_i64) != Some(expected)
            {
                continue;
            }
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
    phases.reverse();
    Ok(phases)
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
    let log_type = match json_string(record, "type") {
        Some(value) => value,
        None => fallback_kind.as_str().to_string(),
    };
    let mut event = json_string(record, "event");
    if event.is_none() {
        event = json_string(record, "phase");
    }
    let message = json_string(record, "message").map(|text| sanitize_log_text(&text));
    let mut raw = record.clone();
    if let Some(text) = &message
        && let Some(object) = raw.as_object_mut()
    {
        object.insert("message".to_string(), Value::String(text.clone()));
    }
    Some(LogEntryView {
        time: json_string(record, "time").unwrap_or_default(),
        level: json_string(record, "level").unwrap_or_else(|| "info".to_string()),
        log_type,
        workspace_id: json_string(record, "workspace_id"),
        plugin_id: json_string(record, "plugin_id"),
        event,
        result: json_string(record, "result"),
        message,
        elapsed_ms: record.get("elapsed_ms").and_then(Value::as_u64),
        raw,
    })
}

// 判断一条日志是否满足筛选条件。
fn matches_filter(entry: &LogEntryView, filter: &LogFilter) -> bool {
    if let Some(kind) = filter.log_type
        && entry.log_type != kind.as_str()
    {
        return false;
    }
    if !filter.levels.is_empty() {
        let entry_level = entry.level.to_ascii_lowercase();
        let mut matched = false;
        for level in &filter.levels {
            if entry_level == level.to_ascii_lowercase() {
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

// 判断日志日期是否落在清理条件范围内。
fn date_in_cleanup_range(date: &str, filter: &LogCleanupFilter) -> bool {
    if let Some(before) = &filter.before_date
        && date >= before.as_str()
    {
        return false;
    }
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
    true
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
