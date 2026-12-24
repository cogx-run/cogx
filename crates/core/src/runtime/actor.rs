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
use std::sync::mpsc::Receiver;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::mpsc::Sender;
use std::sync::mpsc::channel;
use std::time::Duration;
use std::time::Instant;

use crate::MountSourceRegistry;
use crate::logs::JsonlLogger;
use crate::runtime::ports::MetricsPort;
use crate::runtime::ports::WindowPort;
use crate::runtime::timer::TimerService;

use super::state::CoreRuntime;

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
    /// 命令队列发送端；标准库发送端不是 Sync，用互斥锁包一层以共享。
    sender: Mutex<Sender<CoreMessage>>,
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
        let (sender, receiver) = channel::<CoreMessage>();
        let shared = Arc::new(CoreShared {
            sender: Mutex::new(sender),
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
        let thread_shared = Arc::clone(&shared);
        let builder = std::thread::Builder::new().name("cogx-core".to_string());
        builder
            .spawn(move || {
                let _ = thread_shared.actor_thread.set(std::thread::current().id());
                run_actor(runtime, receiver, weak);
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

    // 把消息投递到 Core 线程队列；Core 线程已退出时返回错误。
    fn send(&self, message: CoreMessage) -> anyhow::Result<()> {
        let sender = self
            .shared
            .sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        sender
            .send(message)
            .map_err(|_| anyhow::anyhow!("core actor is stopped"))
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
fn run_actor(mut runtime: CoreRuntime, receiver: Receiver<CoreMessage>, weak: WeakCoreHandle) {
    runtime.attach_self_handle(weak);
    let mut timers: BinaryHeap<ScheduledJob> = BinaryHeap::new();
    let mut sequence: u64 = 0;
    loop {
        drain_due_jobs(&mut runtime, &mut timers);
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
        match message {
            CoreMessage::Run(job) => job(&mut runtime),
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

// 执行全部已到期的延迟任务；同一批次按到期时间与入队序号依次执行。
fn drain_due_jobs(runtime: &mut CoreRuntime, timers: &mut BinaryHeap<ScheduledJob>) {
    loop {
        let due = match timers.peek() {
            Some(next) => next.due <= Instant::now(),
            None => false,
        };
        if !due {
            return;
        }
        if let Some(scheduled) = timers.pop() {
            (scheduled.job)(runtime);
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
