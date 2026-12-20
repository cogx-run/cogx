//! 日志独立模块：JSONL 系统/审计、启动阶段与占用快照。
//!
//! 业务线程只捕获时间与字段后非阻塞投递到有界内存队列；序列化、按日分卷与写盘
//! 全部由独立写线程串行完成。队列满时丢弃当前记录并累计丢弃数，由写线程补写摘要。
//! 日志是宿主内部旁路，写日志本身不校验令牌，也不阻塞主流程。

use std::collections::HashMap;
use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::sync::mpsc::SyncSender;
use std::sync::mpsc::TrySendError;
use std::sync::mpsc::sync_channel;
use std::thread::JoinHandle;
use std::time::SystemTime;

use crate::contract::LogCleanupResult;
use crate::contract::LogExportResult;
use crate::contract::LogQueryResult;
use crate::contract::PluginId;
use crate::contract::StartupPhaseView;
use crate::contract::WorkspaceId;
use crate::time::format_timestamp;

use super::LogCleanupFilter;
use super::LogFilter;
use super::cleanup_logs;
use super::export_entries;
use super::latest_startup_phases;
use super::read_entries;

/// 有界日志队列容量；业务线程只做非阻塞 `try_send`。
const LOG_QUEUE_CAPACITY: usize = 4096;

/// 投递到写线程的日志记录：已拥有字段与事件时间，序列化留给写线程。
#[derive(Debug)]
enum QueuedRecord {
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

/// 写线程命令：写记录或刷出队列屏障。
enum LogCommand {
    Record(QueuedRecord),
    Flush(Sender<()>),
}

/// 已注册的活跃写线程句柄，供 `flush_root` 按日志根目录定位。
struct RegistryEntry {
    id: u64,
    sender: SyncSender<LogCommand>,
}

static LOG_REGISTRY: OnceLock<Mutex<HashMap<PathBuf, Vec<RegistryEntry>>>> = OnceLock::new();
static NEXT_LOGGER_ID: AtomicU64 = AtomicU64::new(1);

// 登记日志写线程；返回实例编号供 Drop 时精确摘除。
fn register_logger(root: &Path, sender: SyncSender<LogCommand>) -> u64 {
    let id = NEXT_LOGGER_ID.fetch_add(1, Ordering::SeqCst);
    let registry = LOG_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = match registry.lock() {
        Ok(value) => value,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard
        .entry(root.to_path_buf())
        .or_default()
        .push(RegistryEntry { id, sender });
    id
}

// 摘除日志写线程登记，避免 flush 指向已关闭的通道。
fn unregister_logger(root: &Path, id: u64) {
    let Some(registry) = LOG_REGISTRY.get() else {
        return;
    };
    let mut guard = match registry.lock() {
        Ok(value) => value,
        Err(poisoned) => poisoned.into_inner(),
    };
    let mut remove_root = false;
    if let Some(entries) = guard.get_mut(root) {
        entries.retain(|entry| entry.id != id);
        remove_root = entries.is_empty();
    }
    if remove_root {
        guard.remove(root);
    }
}

/// 刷出指定日志根目录下所有活跃写线程已入队的记录。
///
/// 日志查询、导出与清理前调用；测试读取日志文件前也用它保证确定性。
pub fn flush_root(root: &Path) {
    let senders: Vec<SyncSender<LogCommand>> = {
        let Some(registry) = LOG_REGISTRY.get() else {
            return;
        };
        let guard = match registry.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        match guard.get(root) {
            Some(entries) => entries.iter().map(|entry| entry.sender.clone()).collect(),
            None => return,
        }
    };
    for sender in senders {
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        if sender.send(LogCommand::Flush(done_tx)).is_ok() {
            let _ = done_rx.recv();
        }
    }
}

/// 全局 JSONL 日志句柄：业务方法只做非阻塞投递，写入由独立线程完成。
#[derive(Debug)]
pub struct JsonlLogger {
    /// 日志根目录，系统日志落在根下、启动日志落在 `startup/` 子目录。
    root: PathBuf,
    /// 在全局登记表中的实例编号；写线程启动失败时为 0。
    id: u64,
    /// 有界队列发送端；写线程启动失败时为空，日志变为无操作。
    sender: Option<SyncSender<LogCommand>>,
    /// 队列满时丢弃的记录数，由写线程消费并补写摘要。
    dropped: Arc<AtomicU64>,
    /// 写线程句柄；Drop 时关闭队列并等待排空。
    writer: Option<JoinHandle<()>>,
}

impl JsonlLogger {
    /// 创建日志句柄并启动独立写线程；写线程启动失败时退化为无操作，不阻断业务。
    pub fn new(root: PathBuf) -> Self {
        let dropped = Arc::new(AtomicU64::new(0));
        let (sender, receiver) = sync_channel(LOG_QUEUE_CAPACITY);
        let writer_root = root.clone();
        let writer_dropped = Arc::clone(&dropped);
        let writer = match std::thread::Builder::new()
            .name("cogx-log-writer".to_string())
            .spawn(move || writer_loop(writer_root, receiver, writer_dropped))
        {
            Ok(handle) => Some(handle),
            Err(error) => {
                eprintln!("[cogx] failed to spawn log writer thread: {error}");
                None
            }
        };
        if writer.is_none() {
            return Self {
                root,
                id: 0,
                sender: None,
                dropped,
                writer: None,
            };
        }
        let id = register_logger(&root, sender.clone());
        Self {
            root,
            id,
            sender: Some(sender),
            dropped,
            writer,
        }
    }

    /// 写入一条启动阶段记录到 `logs/startup/YYYY-MM-DD.jsonl`。
    pub fn log_startup(
        &self,
        level: &str,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        phase: &str,
        elapsed_ms: u64,
        message: Option<&str>,
    ) {
        self.enqueue(QueuedRecord::Startup {
            time: SystemTime::now(),
            level: level.to_string(),
            workspace_id: workspace_id.as_str().to_string(),
            plugin_id: plugin_id.as_str().to_string(),
            phase: phase.to_string(),
            elapsed_ms,
            message: message.map(str::to_string),
        });
    }

    /// 日志根目录位置，供日志查询、导出与清理复用。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 写入一条占用指标快照到 `logs/usage/YYYY-MM-DD.jsonl`。
    ///
    /// 内存估算拿不到时 `memory_bytes` 输出 null；CogX 自身内存不写入该日志。
    #[allow(clippy::too_many_arguments)]
    pub fn log_usage(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        code_bytes: u64,
        data_bytes: u64,
        quota_bytes: u64,
        last_write_at: Option<i64>,
        memory_bytes: Option<u64>,
    ) {
        self.enqueue(QueuedRecord::Usage {
            time: SystemTime::now(),
            workspace_id: workspace_id.as_str().to_string(),
            plugin_id: plugin_id.as_str().to_string(),
            code_bytes,
            data_bytes,
            quota_bytes,
            last_write_at,
            memory_bytes,
        });
    }

    /// 写入一条系统错误日志到 `logs/YYYY-MM-DD.jsonl`。
    pub fn log_system(
        &self,
        level: &str,
        workspace_id: Option<&WorkspaceId>,
        plugin_id: Option<&PluginId>,
        event: &str,
        result: &str,
        message: Option<&str>,
    ) {
        self.enqueue(QueuedRecord::System {
            time: SystemTime::now(),
            level: level.to_string(),
            workspace_id: workspace_id.map(|value| value.as_str().to_string()),
            plugin_id: plugin_id.map(|value| value.as_str().to_string()),
            event: event.to_string(),
            result: result.to_string(),
            message: message.map(str::to_string),
        });
    }

    /// 等待当前队列中的记录全部写入磁盘；查询、导出、清理与测试使用。
    pub fn flush(&self) {
        let Some(sender) = &self.sender else {
            return;
        };
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        if sender.send(LogCommand::Flush(done_tx)).is_ok() {
            let _ = done_rx.recv();
        }
    }

    /// 刷出队列后按时间倒序读取匹配日志，避免刚写入的记录不可见。
    pub fn read_entries(
        &self,
        filter: &LogFilter,
        offset: usize,
        limit: usize,
    ) -> anyhow::Result<LogQueryResult> {
        self.flush();
        read_entries(&self.root, filter, offset, limit)
    }

    /// 刷出队列后导出当前筛选结果，返回导出文件路径与统计。
    pub fn export_entries(
        &self,
        filter: &LogFilter,
        now: SystemTime,
    ) -> anyhow::Result<LogExportResult> {
        self.flush();
        export_entries(&self.root, filter, now)
    }

    /// 刷出队列后按日期范围与类型清理日志文件。
    pub fn cleanup_logs(&self, filter: &LogCleanupFilter) -> anyhow::Result<LogCleanupResult> {
        self.flush();
        cleanup_logs(&self.root, filter)
    }

    /// 刷出队列后读取插件最近一次启动的各阶段耗时。
    pub fn latest_startup_phases(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<Vec<StartupPhaseView>> {
        self.flush();
        latest_startup_phases(&self.root, workspace_id, plugin_id)
    }

    // 非阻塞投递到写线程队列；队列满只累计丢弃计数，不等待也不报错。
    fn enqueue(&self, record: QueuedRecord) {
        let Some(sender) = &self.sender else {
            return;
        };
        match sender.try_send(LogCommand::Record(record)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
            Err(TrySendError::Disconnected(_)) => {}
        }
    }
}

impl Drop for JsonlLogger {
    fn drop(&mut self) {
        if self.id != 0 {
            unregister_logger(&self.root, self.id);
        }
        // 关闭发送端后写线程会排空队列再退出；join 确保退出前写盘完成。
        self.sender.take();
        if let Some(handle) = self.writer.take() {
            let _ = handle.join();
        }
    }
}

// 写线程主循环：串行序列化与写盘，Flush 命令保证此前记录全部落盘后应答。
fn writer_loop(root: PathBuf, receiver: Receiver<LogCommand>, dropped: Arc<AtomicU64>) {
    loop {
        match receiver.recv() {
            Ok(LogCommand::Record(record)) => {
                write_queued_record(&root, &record);
                write_dropped_summary(&root, &dropped);
            }
            Ok(LogCommand::Flush(done)) => {
                write_dropped_summary(&root, &dropped);
                let _ = done.send(());
            }
            Err(_) => {
                write_dropped_summary(&root, &dropped);
                break;
            }
        }
    }
}

// 把队列记录序列化为 JSON 行并追加到对应按日文件。
fn write_queued_record(root: &Path, record: &QueuedRecord) {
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
    let line = match serde_json::to_string(&value) {
        Ok(value) => value,
        Err(_) => return,
    };
    append_line(root, relative_dir, &date, &line);
}

// 若队列曾满，把累计丢弃数写成一条系统摘要记录。
fn write_dropped_summary(root: &Path, dropped: &Arc<AtomicU64>) {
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
        append_line(root, "", &date, &line);
    }
}

// 追加一行 JSONL 到对应按日文件；失败只在终端提示，不影响业务。
fn append_line(root: &Path, relative_dir: &str, date: &str, line: &str) {
    let mut payload = line.to_string();
    payload.push('\n');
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
    let file = OpenOptions::new().create(true).append(true).open(&path);
    let mut file = match file {
        Ok(value) => value,
        Err(error) => {
            eprintln!("[cogx] failed to open log file: {error}");
            return;
        }
    };
    if let Err(error) = file.write_all(payload.as_bytes()) {
        eprintln!("[cogx] failed to write log record: {error}");
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::JsonlLogger;
    use super::flush_root;
    use super::write_dropped_summary;
    use crate::contract::PluginId;
    use crate::contract::WorkspaceId;
    use crate::time::format_timestamp;
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    use std::time::UNIX_EPOCH;

    // 读取 startup 子目录下全部 JSONL 行，供断言记录数量与内容。
    fn read_all_lines(root: &Path) -> anyhow::Result<Vec<String>> {
        let directory = root.join("startup");
        let mut lines: Vec<String> = Vec::new();
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
                continue;
            }
            let text = fs::read_to_string(&path)?;
            for line in text.lines() {
                if !line.trim().is_empty() {
                    lines.push(line.to_string());
                }
            }
        }
        Ok(lines)
    }

    // 覆盖：Unix 纪元与当日最后一毫秒的 UTC 日期/时间格式。
    #[test]
    fn formats_epoch_and_end_of_day() -> anyhow::Result<()> {
        let (date, timestamp) = format_timestamp(UNIX_EPOCH);
        assert_eq!(date, "1970-01-01");
        assert_eq!(timestamp, "1970-01-01T00:00:00.000Z");

        let time = UNIX_EPOCH + Duration::from_millis(86_400_000 - 1);
        let (date, timestamp) = format_timestamp(time);
        assert_eq!(date, "1970-01-01");
        assert_eq!(timestamp, "1970-01-01T23:59:59.999Z");
        Ok(())
    }

    // 覆盖：闰日时间正确换算，纪元之前回退 1970-01-01。
    #[test]
    fn formats_leap_day_and_pre_epoch_falls_back() -> anyhow::Result<()> {
        // 2024-02-29T12:34:56.789Z
        let time = UNIX_EPOCH + Duration::from_millis(1_709_210_096_789);
        let (date, timestamp) = format_timestamp(time);
        assert_eq!(date, "2024-02-29");
        assert_eq!(timestamp, "2024-02-29T12:34:56.789Z");

        let before_epoch = match UNIX_EPOCH.checked_sub(Duration::from_secs(1)) {
            Some(value) => value,
            None => UNIX_EPOCH,
        };
        let (date, timestamp) = format_timestamp(before_epoch);
        assert_eq!(date, "1970-01-01");
        assert_eq!(timestamp, "1970-01-01T00:00:00.000Z");
        Ok(())
    }

    // 覆盖：启动日志由写线程写入 startup 目录，字段与可选 message 正确输出。
    #[test]
    fn writes_startup_jsonl_records() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("log-write")?;
        let logger = JsonlLogger::new(root.clone());
        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_id = PluginId::parse("local.alpha")?;
        logger.log_startup("info", &workspace_id, &plugin_id, "token_ready", 0, None);
        logger.log_startup(
            "warn",
            &workspace_id,
            &plugin_id,
            "page_ready",
            12_345,
            Some("slow page load"),
        );
        logger.flush();

        let lines = read_all_lines(&root)?;
        assert_eq!(lines.len(), 2);
        let first: serde_json::Value = serde_json::from_str(&lines[0])?;
        assert_eq!(first["type"], "startup");
        assert_eq!(first["level"], "info");
        assert_eq!(first["workspace_id"], "w-00");
        assert_eq!(first["plugin_id"], "local.alpha");
        assert_eq!(first["phase"], "token_ready");
        assert_eq!(first["elapsed_ms"], 0);
        assert!(first.get("message").is_none());
        assert!(first["time"].as_str().unwrap_or("").ends_with('Z'));

        let second: serde_json::Value = serde_json::from_str(&lines[1])?;
        assert_eq!(second["level"], "warn");
        assert_eq!(second["elapsed_ms"], 12_345);
        assert_eq!(second["message"], "slow page load");

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：系统日志写入根目录，支持带插件身份与全局无身份两种记录。
    #[test]
    fn writes_system_jsonl_records() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("log-system")?;
        let logger = JsonlLogger::new(root.clone());
        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_id = PluginId::parse("local.alpha")?;
        logger.log_system(
            "error",
            Some(&workspace_id),
            Some(&plugin_id),
            "events.emit",
            "INVALID_ARGUMENT",
            Some("invalid plugin identity"),
        );
        logger.log_system("error", None, None, "server", "stopped", Some("boom"));
        logger.flush();

        let mut lines: Vec<String> = Vec::new();
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
                continue;
            }
            let text = fs::read_to_string(&path)?;
            for line in text.lines() {
                lines.push(line.to_string());
            }
        }
        lines.sort();
        assert_eq!(lines.len(), 2);
        let mut has_plugin_record = false;
        let mut has_server_record = false;
        for line in &lines {
            let record: serde_json::Value = serde_json::from_str(line)?;
            assert_eq!(record["type"], "system");
            assert_eq!(record["level"], "error");
            if record["event"] == "events.emit" {
                assert_eq!(record["workspace_id"], "w-00");
                assert_eq!(record["plugin_id"], "local.alpha");
                assert_eq!(record["result"], "INVALID_ARGUMENT");
                assert_eq!(record["message"], "invalid plugin identity");
                has_plugin_record = true;
            }
            if record["event"] == "server" {
                assert!(record["workspace_id"].is_null());
                assert!(record["plugin_id"].is_null());
                assert_eq!(record["result"], "stopped");
                has_server_record = true;
            }
        }
        assert!(has_plugin_record);
        assert!(has_server_record);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：多线程并发投递时写线程串行落盘，每条记录都是完整 JSON 行。
    #[test]
    fn concurrent_writes_keep_jsonl_lines_intact() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("log-concurrent")?;
        let logger = Arc::new(JsonlLogger::new(root.clone()));
        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_id = PluginId::parse("local.alpha")?;
        let mut handles = Vec::new();
        for thread_index in 0..4 {
            let thread_logger = Arc::clone(&logger);
            let thread_workspace = workspace_id.clone();
            let thread_plugin = plugin_id.clone();
            handles.push(std::thread::spawn(move || {
                for item_index in 0..10 {
                    let elapsed = thread_index * 100 + item_index;
                    thread_logger.log_startup(
                        "info",
                        &thread_workspace,
                        &thread_plugin,
                        "phase",
                        elapsed,
                        None,
                    );
                }
            }));
        }
        for handle in handles {
            if handle.join().is_err() {
                return Err(anyhow::anyhow!("log writer thread panicked"));
            }
        }
        logger.flush();
        let lines = read_all_lines(&root)?;
        assert_eq!(lines.len(), 40);
        for line in &lines {
            let record: serde_json::Value = serde_json::from_str(line)?;
            assert_eq!(record["type"], "startup");
        }
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：按根目录刷出队列后无需显式 flush 即可立即读到新日志。
    #[test]
    fn flushes_registered_logger_by_root() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("log-flush-root")?;
        let logger = JsonlLogger::new(root.clone());
        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_id = PluginId::parse("local.alpha")?;
        logger.log_startup("info", &workspace_id, &plugin_id, "page_ready", 8, None);
        flush_root(&root);
        let lines = read_all_lines(&root)?;
        assert_eq!(lines.len(), 1);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：句柄销毁时关闭队列并排空剩余记录。
    #[test]
    fn drains_pending_records_on_drop() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("log-drop-drain")?;
        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_id = PluginId::parse("local.alpha")?;
        let logger = JsonlLogger::new(root.clone());
        logger.log_startup("info", &workspace_id, &plugin_id, "token_ready", 0, None);
        drop(logger);
        let lines = read_all_lines(&root)?;
        assert_eq!(lines.len(), 1);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：队列满累计的丢弃计数由写线程写成一条 log.dropped 摘要并清零。
    #[test]
    fn writes_dropped_summary_and_resets_counter() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("log-dropped")?;
        let dropped = Arc::new(AtomicU64::new(3));
        write_dropped_summary(&root, &dropped);
        assert_eq!(dropped.load(Ordering::Relaxed), 0);
        let mut found = false;
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
                continue;
            }
            let text = fs::read_to_string(&path)?;
            for line in text.lines() {
                let record: serde_json::Value = serde_json::from_str(line)?;
                if record["event"] == "log.dropped" {
                    assert_eq!(record["type"], "system");
                    assert_eq!(record["level"], "warn");
                    assert_eq!(record["result"], "DROPPED");
                    assert!(record["message"].as_str().unwrap_or("").contains('3'));
                    found = true;
                }
            }
        }
        assert!(found);
        // 计数已清零时再次调用不写任何记录。
        write_dropped_summary(&root, &dropped);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
