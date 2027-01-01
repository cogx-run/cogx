//! 日志独立模块：JSONL 系统/审计、启动阶段与占用快照。
//!
//! 业务线程只捕获时间与字段后非阻塞投递到有界内存队列；序列化、按日分卷与写盘
//! 全部由独立写线程串行完成。队列满时丢弃当前记录并累计丢弃数，由写线程补写摘要。
//! 日志是宿主内部旁路，写日志本身不校验令牌，也不阻塞主流程。

use std::collections::HashMap;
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
use crate::error::CogxError;

use super::LogFilter;
use super::cleanup_logs;
use super::export_entries;
use super::latest_startup_phases;
use super::read_entries;
mod record;

use crate::lock_recover;
use record::LogSink;
use record::QueuedRecord;
use record::write_dropped_summary;
use record::write_queued_record;

/// 有界日志队列容量；业务线程只做非阻塞 `try_send`。
const LOG_QUEUE_CAPACITY: usize = 4096;

/// 写线程命令：写记录、刷出队列屏障或按筛选条件清理日志。
enum LogCommand {
    Record(QueuedRecord),
    Flush(Sender<()>),
    Cleanup {
        filter: LogFilter,
        reply: Sender<anyhow::Result<LogCleanupResult>>,
    },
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
    let mut guard = lock_recover(registry);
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
    let mut guard = lock_recover(registry);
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
        let guard = lock_recover(registry);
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
                eprintln!(
                    "[cogx][log] failed to spawn log writer thread; all logs will be dropped for this run: {error}"
                );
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
    ///
    /// `started_at` 为本次启动的起始时间（Unix 毫秒），同一实例一次启动的各阶段传同一个值，
    /// 读取时据此只聚合同一次启动的记录，避免不同批次阶段混在一起。
    #[allow(clippy::too_many_arguments)]
    pub fn log_startup(
        &self,
        level: &str,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        phase: &str,
        elapsed_ms: u64,
        message: Option<&str>,
        started_at: i64,
    ) {
        self.enqueue(QueuedRecord::Startup {
            time: SystemTime::now(),
            level: level.to_string(),
            workspace_id: workspace_id.as_str().to_string(),
            plugin_id: plugin_id.as_str().to_string(),
            phase: phase.to_string(),
            elapsed_ms,
            message: message.map(str::to_string),
            started_at,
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

    /// 刷出队列后按时间倒序分页读取匹配日志，避免刚写入的记录不可见。
    pub fn read_entries(
        &self,
        filter: &LogFilter,
        page: usize,
        page_size: usize,
    ) -> anyhow::Result<LogQueryResult> {
        self.flush();
        read_entries(&self.root, filter, page, page_size)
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

    /// 按筛选条件逐条清理日志：交给写线程先刷盘并释放文件句柄，避免占用与并发写入冲突。
    pub fn cleanup_logs(&self, filter: &LogFilter) -> anyhow::Result<LogCleanupResult> {
        let Some(sender) = &self.sender else {
            return cleanup_logs(&self.root, filter);
        };
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        if sender
            .send(LogCommand::Cleanup {
                filter: filter.clone(),
                reply: reply_tx,
            })
            .is_err()
        {
            return cleanup_logs(&self.root, filter);
        }
        reply_rx
            .recv()
            .map_err(|_| CogxError::internal("log cleanup worker stopped"))?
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
    let mut sink = LogSink::new();
    loop {
        match receiver.recv() {
            Ok(LogCommand::Record(record)) => {
                write_queued_record(&root, &record, &mut sink);
                write_dropped_summary(&root, &dropped, &mut sink);
            }
            Ok(LogCommand::Flush(done)) => {
                write_dropped_summary(&root, &dropped, &mut sink);
                sink.flush_all();
                let _ = done.send(());
            }
            Ok(LogCommand::Cleanup { filter, reply }) => {
                write_dropped_summary(&root, &dropped, &mut sink);
                sink.flush_and_close();
                let outcome = cleanup_logs(&root, &filter);
                let _ = reply.send(outcome);
            }
            Err(_) => {
                write_dropped_summary(&root, &dropped, &mut sink);
                sink.flush_all();
                break;
            }
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
