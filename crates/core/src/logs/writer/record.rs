use cogx_fs as fs;
use cogx_fs::File;
use cogx_fs::OpenOptions;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use crate::time::format_timestamp;

use super::super::sanitize_json_strings;

/// 投递到写线程的日志记录：已拥有字段与事件时间，序列化留给写线程。
#[derive(Debug)]
pub(super) enum QueuedRecord {
    System {
        time: SystemTime,
        level: String,
        workspace_id: Option<String>,
        plugin_id: Option<String>,
        event: String,
        result: String,
        message: Option<String>,
    },
    Startup {
        time: SystemTime,
        level: String,
        workspace_id: String,
        plugin_id: String,
        phase: String,
        elapsed_ms: u64,
        message: Option<String>,
        /// 本次启动的起始时间（Unix 毫秒），同一实例一次启动的各阶段共用，用于批次关联。
        started_at: i64,
    },
    Usage {
        time: SystemTime,
        workspace_id: String,
        plugin_id: String,
        code_bytes: u64,
        data_bytes: u64,
        quota_bytes: u64,
        last_write_at: Option<i64>,
        memory_bytes: Option<u64>,
    },
}

// 写线程持有的日志文件句柄表：按（子目录、日期）复用打开的文件，切日时回收旧句柄。
#[derive(Default)]
pub(super) struct LogSink {
    /// 键为（相对目录、日期），值为以追加模式打开的文件句柄。
    files: HashMap<(String, String), File>,
}

impl LogSink {
    /// 创建空的句柄表。
    pub(super) fn new() -> Self {
        Self::default()
    }

    // 追加一行 JSONL 到对应按日文件；首次打开时创建目录并复用后续句柄。
    pub(super) fn append(&mut self, root: &Path, relative_dir: &str, date: &str, line: &str) {
        let mut payload = line.to_string();
        payload.push('\n');
        let key = (relative_dir.to_string(), date.to_string());
        if !self.files.contains_key(&key) {
            let directory = if relative_dir.is_empty() {
                root.to_path_buf()
            } else {
                root.join(relative_dir)
            };
            if let Err(error) = fs::create_dir_all(&directory) {
                eprintln!("[cogx] failed to create log directory: {error}");
                return;
            }
            let path = directory.join(format!("{date}.jsonl"));
            match OpenOptions::new().create(true).append(true).open(&path) {
                Ok(file) => {
                    // 切到新日期后关闭旧日期句柄，避免长期运行句柄堆积。
                    self.files.retain(|(_, old_date), _| old_date == date);
                    self.files.insert(key.clone(), file);
                }
                Err(error) => {
                    eprintln!("[cogx] failed to open log file: {error}");
                    return;
                }
            }
        }
        if let Some(file) = self.files.get_mut(&key)
            && let Err(error) = file.write_all(payload.as_bytes())
        {
            eprintln!("[cogx] failed to write log record: {error}");
        }
    }

    /// 把所有已打开的日志句柄刷到磁盘；Flush 屏障与线程退出前调用。
    pub(super) fn flush_all(&mut self) {
        for file in self.files.values_mut() {
            if let Err(error) = file.flush() {
                eprintln!("[cogx] failed to flush log file: {error}");
            }
        }
    }

    /// 刷盘后释放全部日志文件句柄；清理日志前调用，避免 Windows 占用与后续写入错乱。
    pub(super) fn flush_and_close(&mut self) {
        self.flush_all();
        self.files.clear();
    }
}

// 把队列记录序列化为 JSON 行并追加到对应按日文件。
pub(super) fn write_queued_record(root: &Path, record: &QueuedRecord, sink: &mut LogSink) {
    let (relative_dir, date, value) = match record {
        QueuedRecord::System {
            time,
            level,
            workspace_id,
            plugin_id,
            event,
            result,
            message,
        } => {
            let (date, timestamp) = format_timestamp(*time);
            let mut value = serde_json::json!({
                "time": timestamp,
                "level": level,
                "type": "system",
                "workspace_id": workspace_id,
                "plugin_id": plugin_id,
                "event": event,
                "result": result,
            });
            if let Some(text) = message
                && let Some(object) = value.as_object_mut()
            {
                object.insert(
                    "message".to_string(),
                    serde_json::Value::String(text.clone()),
                );
            }
            ("", date, value)
        }
        QueuedRecord::Startup {
            time,
            level,
            workspace_id,
            plugin_id,
            phase,
            elapsed_ms,
            message,
            started_at,
        } => {
            let (date, timestamp) = format_timestamp(*time);
            let mut value = serde_json::json!({
                "time": timestamp,
                "level": level,
                "type": "startup",
                "workspace_id": workspace_id,
                "plugin_id": plugin_id,
                "phase": phase,
                "elapsed_ms": elapsed_ms,
                "started_at": started_at,
            });
            if let Some(text) = message
                && let Some(object) = value.as_object_mut()
            {
                object.insert(
                    "message".to_string(),
                    serde_json::Value::String(text.clone()),
                );
            }
            ("startup", date, value)
        }
        QueuedRecord::Usage {
            time,
            workspace_id,
            plugin_id,
            code_bytes,
            data_bytes,
            quota_bytes,
            last_write_at,
            memory_bytes,
        } => {
            let (date, timestamp) = format_timestamp(*time);
            let value = serde_json::json!({
                "time": timestamp,
                "level": "info",
                "type": "usage",
                "workspace_id": workspace_id,
                "plugin_id": plugin_id,
                "code_bytes": code_bytes,
                "data_bytes": data_bytes,
                "quota_bytes": quota_bytes,
                "last_write_at": last_write_at,
                "memory_bytes": memory_bytes,
            });
            ("usage", date, value)
        }
    };
    let mut value = value;
    sanitize_json_strings(&mut value);
    let line = match serde_json::to_string(&value) {
        Ok(value) => value,
        Err(_) => return,
    };
    sink.append(root, relative_dir, &date, &line);
}

// 若队列曾满，把累计丢弃数写成一条系统摘要记录。
pub(super) fn write_dropped_summary(root: &Path, dropped: &Arc<AtomicU64>, sink: &mut LogSink) {
    let count = dropped.swap(0, Ordering::Relaxed);
    if count == 0 {
        return;
    }
    let (date, timestamp) = format_timestamp(SystemTime::now());
    let record = serde_json::json!({
        "time": timestamp,
        "level": "warn",
        "type": "system",
        "workspace_id": serde_json::Value::Null,
        "plugin_id": serde_json::Value::Null,
        "event": "log.dropped",
        "result": "DROPPED",
        "message": format!("dropped {count} log record(s) because the log queue was full"),
    });
    if let Ok(line) = serde_json::to_string(&record) {
        sink.append(root, "", &date, &line);
    }
}
