//! Core 单写者执行器：唯一线程持有 `CoreRuntime`，外部通过 `CoreHandle` 排队调用。
//!
//! 所有领域读写都按入队顺序在 Core 线程串行执行，外部不再持有 `Arc<CoreRuntime>`，
//! 也不跨线程拿 Core 内部的锁；延迟任务同样进入同一队列，由 Core 线程按到期时间执行。

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::Weak;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::mpsc::SyncSender;
use std::sync::mpsc::TrySendError;
use std::sync::mpsc::sync_channel;
use std::time::Duration;
use std::time::Instant;

use crate::CogxError;
use crate::MountSourceRegistry;
use crate::contract::ErrorCode;
use crate::logs::JsonlLogger;
use crate::runtime::ports::MetricsPort;
use crate::runtime::ports::WindowPort;
use crate::runtime::timer::TimerService;

use super::state::CoreRuntime;
use crate::lock_recover;

/// Core 命令队列容量上限：队列满时新请求立即失败并返回 `RATE_LIMITED`，避免无界堆积拖垮进程。
pub const CORE_QUEUE_CAPACITY: usize = 256;
/// 单个 Core 任务执行耗时告警阈值（毫秒）：超过后记 `warn` 日志，便于定位阻塞所有请求的慢任务。
pub const CORE_SLOW_JOB_WARN_MS: u64 = 100;

/// 一次在 Core 线程上执行的同步任务；闭包内可读写整个 `CoreRuntime`。
type CoreJob = Box<dyn FnOnce(&mut CoreRuntime) + Send + 'static>;

/// 投递给 Core 线程的消息：立即执行或延迟执行。
enum CoreMessage {
    /// 立即排队的任务。
    Run(CoreJob),
    /// 延迟到指定时长后执行的任务。
    Schedule { delay: Duration, job: CoreJob },
}

/// 延迟任务：按到期时间与入队序号排序，保证同一时刻按提交顺序执行。
struct ScheduledJob {
    /// 到期时刻。
    due: Instant,
    /// 入队序号，用于同到期时刻的稳定排序。
    sequence: u64,
    /// 到期执行的任务。
    job: CoreJob,
}

impl ScheduledJob {
    // 排序键：到期时刻优先，其次入队序号。
    fn sort_key(&self) -> (Instant, u64) {
        (self.due, self.sequence)
    }
}

impl PartialEq for ScheduledJob {
    fn eq(&self, other: &Self) -> bool {
        self.sort_key() == other.sort_key()
    }
}

impl Eq for ScheduledJob {}

impl PartialOrd for ScheduledJob {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ScheduledJob {
    fn cmp(&self, other: &Self) -> Ordering {
        // 标准库 BinaryHeap 是大顶堆，这里反向比较让最早到期的任务先弹出。
        other.sort_key().cmp(&self.sort_key())
    }
}

/// Core 句柄共享数据：发送端、Core 线程标识与旁路基础设施服务。
struct CoreShared {
    /// 命令队列发送端；有界通道，队列满时 `try_send` 立即失败。
    sender: Mutex<SyncSender<CoreMessage>>,
    /// 队列中等待被 Core 线程取走的任务数；只用于观测与日志，不参与调度判定。
    queue_depth: Arc<AtomicUsize>,
    /// Core 线程标识；用于拦截在 Core 线程上自阻塞调用。
    actor_thread: OnceLock<std::thread::ThreadId>,
    /// 日志器：旁路线程安全，直接共享给 Web 服务层与窗口层。
    logger: Arc<JsonlLogger>,
    /// 计时服务：独立线程运行，Core 只负责登记与清理。
    timers: Option<Arc<TimerService>>,
    /// 全局挂载源登记表：跨工作区共享的基础设施。
    mount_sources: Arc<MountSourceRegistry>,
    /// 平台指标端口。
    metrics_port: Arc<dyn MetricsPort>,
    /// 窗口与平台副作用端口。
    window_port: Arc<dyn WindowPort>,
}

/// Core 单写者句柄：克隆代价低，所有实例共享同一条命令队列。
#[derive(Clone)]
pub struct CoreHandle {
    shared: Arc<CoreShared>,
}

/// Core 句柄的弱引用：供 `CoreRuntime` 内部安排延迟任务，避免与 Core 线程互相持有。
#[derive(Clone)]
pub struct WeakCoreHandle {
    shared: Weak<CoreShared>,
}

impl WeakCoreHandle {
    /// 尝试升级为强句柄；Core 线程与外部句柄都已释放时返回 None。
    pub fn upgrade(&self) -> Option<CoreHandle> {
        self.shared.upgrade().map(|shared| CoreHandle { shared })
    }
}

impl CoreHandle {
    /// 启动 Core 线程并接管运行时；线程随最后一个强句柄释放而退出。
    pub fn spawn(runtime: CoreRuntime) -> anyhow::Result<Self> {
        let logger = Arc::clone(&runtime.logger);
        let timers = runtime.timers.clone();
        let mount_sources = Arc::clone(&runtime.mount_sources);
        let metrics_port = Arc::clone(&runtime.metrics_port);
        let window_port = Arc::clone(&runtime.window_port);
        let (sender, receiver) = sync_channel::<CoreMessage>(CORE_QUEUE_CAPACITY);
        let queue_depth = Arc::new(AtomicUsize::new(0));
        let shared = Arc::new(CoreShared {
            sender: Mutex::new(sender),
            queue_depth: Arc::clone(&queue_depth),
            actor_thread: OnceLock::new(),
            logger,
            timers,
            mount_sources,
            metrics_port,
            window_port,
        });
        let handle = Self {
            shared: Arc::clone(&shared),
        };
        let weak = handle.weak();
        // 线程只持弱引用记录线程标识：若持强引用，最后一个句柄释放后发送端仍不会断开，线程无法退出。
        let thread_weak = Arc::downgrade(&shared);
        let builder = std::thread::Builder::new().name("cogx-core".to_string());
        builder
            .spawn(move || {
                if let Some(shared) = thread_weak.upgrade() {
                    let _ = shared.actor_thread.set(std::thread::current().id());
                }
                run_actor(runtime, receiver, weak, queue_depth);
            })
            .map_err(|error| anyhow::anyhow!("failed to spawn core actor thread: {error}"))?;
        Ok(handle)
    }

    /// 创建弱引用，供运行时内部安排延迟任务。
    pub fn weak(&self) -> WeakCoreHandle {
        WeakCoreHandle {
            shared: Arc::downgrade(&self.shared),
        }
    }

    /// 异步提交一项 Core 操作并等待结果；在异步处理器中使用。
    pub async fn call<F, R>(&self, job: F) -> anyhow::Result<R>
    where
        F: FnOnce(&mut CoreRuntime) -> R + Send + 'static,
        R: Send + 'static,
    {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.send(CoreMessage::Run(Box::new(move |core| {
            let result = job(core);
            let _ = sender.send(result);
        })))?;
        receiver
            .await
            .map_err(|_| anyhow::anyhow!("core actor is stopped"))
    }

    /// 同步提交一项 Core 操作并等待结果；在同步入口（窗口层、托盘、同步处理器）中使用。
    pub fn call_blocking<F, R>(&self, job: F) -> anyhow::Result<R>
    where
        F: FnOnce(&mut CoreRuntime) -> R + Send + 'static,
        R: Send + 'static,
    {
        self.ensure_not_actor_thread()?;
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        self.send(CoreMessage::Run(Box::new(move |core| {
            let result = job(core);
            let _ = sender.send(result);
        })))?;
        receiver
            .recv()
            .map_err(|_| anyhow::anyhow!("core actor is stopped"))
    }

    /// 提交一项延迟任务；到期后与普通任务在同一队列里串行执行。
    pub fn schedule_after<F>(&self, delay: Duration, job: F) -> anyhow::Result<()>
    where
        F: FnOnce(&mut CoreRuntime) + Send + 'static,
    {
        self.send(CoreMessage::Schedule {
            delay,
            job: Box::new(job),
        })
    }

    /// 当前线程是否就是 Core 单写者线程；适配层据此决定直接执行还是排队到 Core 线程。
    pub fn is_actor_thread(&self) -> bool {
        self.shared.actor_thread.get() == Some(&std::thread::current().id())
    }

    /// 当前命令队列中等待执行的任务数，供观测与测试使用。
    pub fn queue_depth(&self) -> usize {
        self.shared
            .queue_depth
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// 日志器；写线程独立运行，可直接跨层共享。
    pub fn logger(&self) -> Arc<JsonlLogger> {
        Arc::clone(&self.shared.logger)
    }

    /// 计时服务；未启用时返回 None。
    pub fn timers(&self) -> Option<Arc<TimerService>> {
        self.shared.timers.clone()
    }

    /// 全局挂载源登记表。
    pub fn mount_sources(&self) -> Arc<MountSourceRegistry> {
        Arc::clone(&self.shared.mount_sources)
    }

    /// 平台指标端口。
    pub fn metrics_port(&self) -> Arc<dyn MetricsPort> {
        Arc::clone(&self.shared.metrics_port)
    }

    /// 窗口与平台副作用端口。
    pub fn window_port(&self) -> Arc<dyn WindowPort> {
        Arc::clone(&self.shared.window_port)
    }

    // 把消息投递到 Core 线程队列：投递前先占一个深度计数，失败回退。
    // 队列满时不再等待，立即返回 `RATE_LIMITED` 并记一条 `core.queue_full` 警告日志。
    fn send(&self, message: CoreMessage) -> anyhow::Result<()> {
        let sender = lock_recover(&self.shared.sender);
        let depth = self
            .shared
            .queue_depth
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        match sender.try_send(message) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => {
                let _ = self
                    .shared
                    .queue_depth
                    .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                self.shared.logger.log_system(
                    "warn",
                    None,
                    None,
                    "core.queue_full",
                    "REJECTED",
                    Some(format!("capacity={CORE_QUEUE_CAPACITY} depth={depth}").as_str()),
                );
                Err(CogxError::new(
                    ErrorCode::RateLimited,
                    "core command queue is full; retry later",
                )
                .into())
            }
            Err(TrySendError::Disconnected(_)) => {
                let _ = self
                    .shared
                    .queue_depth
                    .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                Err(anyhow::anyhow!("core actor is stopped"))
            }
        }
    }

    // 禁止在 Core 线程上同步等待自己，避免自锁死。
    fn ensure_not_actor_thread(&self) -> anyhow::Result<()> {
        if self.shared.actor_thread.get() == Some(&std::thread::current().id()) {
            return Err(anyhow::anyhow!(
                "core call_blocking cannot run on the core actor thread"
            ));
        }
        Ok(())
    }
}

// Core 线程主循环：执行到期延迟任务，等待下一条消息或最近一个延迟任务到期。
fn run_actor(
    mut runtime: CoreRuntime,
    receiver: Receiver<CoreMessage>,
    weak: WeakCoreHandle,
    queue_depth: Arc<AtomicUsize>,
) {
    runtime.attach_self_handle(weak);
    let mut timers: BinaryHeap<ScheduledJob> = BinaryHeap::new();
    let mut sequence: u64 = 0;
    loop {
        drain_due_jobs(&mut runtime, &mut timers, &queue_depth);
        let message = match timers.peek() {
            Some(next) => {
                let wait = next.due.saturating_duration_since(Instant::now());
                match receiver.recv_timeout(wait) {
                    Ok(message) => Some(message),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
            None => match receiver.recv() {
                Ok(message) => Some(message),
                Err(_) => break,
            },
        };
        let Some(message) = message else {
            continue;
        };
        // 消息已从队列取出：先回退深度，再执行任务，保证深度反映的是等待中的任务数。
        let _ = queue_depth.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        match message {
            CoreMessage::Run(job) => {
                let started = Instant::now();
                job(&mut runtime);
                log_slow_job(&runtime, started.elapsed(), &queue_depth);
            }
            CoreMessage::Schedule { delay, job } => {
                sequence = sequence.wrapping_add(1);
                timers.push(ScheduledJob {
                    due: Instant::now() + delay,
                    sequence,
                    job,
                });
            }
        }
    }
}

// 执行全部已到期的延迟任务；同一批次按到期时间与入队序号依次执行，并逐个记录慢任务日志。
fn drain_due_jobs(
    runtime: &mut CoreRuntime,
    timers: &mut BinaryHeap<ScheduledJob>,
    queue_depth: &AtomicUsize,
) {
    loop {
        let due = match timers.peek() {
            Some(next) => next.due <= Instant::now(),
            None => false,
        };
        if !due {
            return;
        }
        if let Some(scheduled) = timers.pop() {
            let started = Instant::now();
            (scheduled.job)(runtime);
            log_slow_job(runtime, started.elapsed(), queue_depth);
        }
    }
}

// 任务耗时超过阈值时记 warn 日志，附带当前队列深度帮助判断是否造成后续请求排队。
fn log_slow_job(runtime: &CoreRuntime, elapsed: Duration, queue_depth: &AtomicUsize) {
    let elapsed_ms = elapsed.as_millis();
    if elapsed_ms < u128::from(CORE_SLOW_JOB_WARN_MS) {
        return;
    }
    let depth = queue_depth.load(std::sync::atomic::Ordering::SeqCst);
    let detail = format!("elapsed_ms={elapsed_ms} queue_depth={depth}");
    runtime.logger.log_system(
        "warn",
        None,
        None,
        "core.slow_job",
        "SLOW",
        Some(detail.as_str()),
    );
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
