//! 宿主唯一计时服务：后台线程独占 `TimerQueue`，外部通过命令信箱提交注册与清理。
//!
//! 队列写入只发生在计时线程，调用方线程不直接改动队列；同一页面的注册与取消按投递顺序串行生效。

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc::SyncSender;
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::Duration;

use crate::TimerFire;
use crate::TimerKind;
use crate::TimerQueue;
use crate::contract::PageConnectionId;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use crate::time::now_unix_ms;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::mpsc::unbounded_channel;

use crate::lock_recover;
use crate::runtime::ports::ClockPort;

/// 心跳唤醒上限：即使没有近期到期项，也每秒醒一次采样时钟，发现休眠或系统时间调整。
const HEARTBEAT_WAIT_MS: u64 = 1000;

/// 注册一项插件定时器的命令：时间在投递线程采样，队列只在计时线程修改。
struct RegisterTimer {
    connection_id: PageConnectionId,
    workspace_id: WorkspaceId,
    plugin_id: PluginId,
    domain: String,
    id: u64,
    kind: TimerKind,
    now_continuous_ms: u64,
    now_wall_ms: i64,
    reply: SyncSender<anyhow::Result<()>>,
}

/// 投递给计时线程的命令：注册、内部任务与各类清理都走命令信封。
enum TimerCommand {
    Register(RegisterTimer),
    RegisterInternal {
        domain: String,
        id: u64,
        kind: TimerKind,
        now_continuous_ms: u64,
        now_wall_ms: i64,
        reply: SyncSender<anyhow::Result<()>>,
    },
    Clear {
        connection_id: PageConnectionId,
        id: u64,
        reply: SyncSender<bool>,
    },
    ClearConnection(PageConnectionId),
    ClearInstance(String),
}

/// 后台线程共享状态：命令信箱、唤醒条件变量、回调用通道、时钟端口与退出标记。
struct TimerShared {
    /// 投递队列；锁只保护命令信封的进出，定时器状态本身由计时线程独占。
    commands: Mutex<VecDeque<TimerCommand>>,
    wake: Condvar,
    fire_sender: UnboundedSender<TimerFire>,
    clock: Arc<dyn ClockPort>,
    shutdown: AtomicBool,
}

impl TimerShared {
    // 投递一条命令并唤醒计时线程。
    fn submit(&self, command: TimerCommand) {
        {
            let mut commands = lock_recover(&self.commands);
            commands.push_back(command);
        }
        self.wake.notify_all();
    }

    // 取走当前全部待处理命令；计时线程每次醒来先执行这里返回的命令。
    fn take_commands(&self) -> Vec<TimerCommand> {
        let mut commands = lock_recover(&self.commands);
        commands.drain(..).collect()
    }
}

/// 定时器服务句柄；持有期间后台线程运行，最后一个引用释放时通知线程退出。
pub struct TimerService {
    shared: Arc<TimerShared>,
}

impl TimerService {
    /// 启动后台计时线程，返回服务句柄与回调用接收端。
    pub fn start(
        clock: Arc<dyn ClockPort>,
    ) -> anyhow::Result<(Self, UnboundedReceiver<TimerFire>)> {
        let (fire_sender, fire_receiver) = unbounded_channel::<TimerFire>();
        let shared = Arc::new(TimerShared {
            commands: Mutex::new(VecDeque::new()),
            wake: Condvar::new(),
            fire_sender,
            clock,
            shutdown: AtomicBool::new(false),
        });
        let worker_shared = Arc::clone(&shared);
        thread::Builder::new()
            .name("cogx-timer".to_string())
            .spawn(move || worker_loop(worker_shared))
            .map_err(|error| anyhow::anyhow!("failed to spawn timer thread: {error}"))?;
        Ok((Self { shared }, fire_receiver))
    }

    /// 注册定时器；等待计时线程执行后返回注册结果（例如配额超限）。
    #[allow(clippy::too_many_arguments)]
    pub fn register(
        &self,
        connection_id: PageConnectionId,
        workspace_id: WorkspaceId,
        plugin_id: PluginId,
        domain: &str,
        id: u64,
        kind: TimerKind,
    ) -> anyhow::Result<()> {
        let (reply, receiver) = sync_channel(1);
        self.shared.submit(TimerCommand::Register(RegisterTimer {
            connection_id,
            workspace_id,
            plugin_id,
            domain: domain.to_string(),
            id,
            kind,
            now_continuous_ms: self.shared.clock.continuous_now_ms(),
            now_wall_ms: now_unix_ms(),
            reply,
        }));
        receiver
            .recv()
            .map_err(|_| anyhow::anyhow!("timer service is stopped"))?
    }

    /// 注册宿主内部定时任务；与插件定时器共用同一队列与心跳。
    pub fn register_internal(&self, domain: &str, id: u64, kind: TimerKind) -> anyhow::Result<()> {
        let (reply, receiver) = sync_channel(1);
        self.shared.submit(TimerCommand::RegisterInternal {
            domain: domain.to_string(),
            id,
            kind,
            now_continuous_ms: self.shared.clock.continuous_now_ms(),
            now_wall_ms: now_unix_ms(),
            reply,
        });
        receiver
            .recv()
            .map_err(|_| anyhow::anyhow!("timer service is stopped"))?
    }

    /// 取消指定连接上的定时器；不存在时返回 `false`。
    pub fn clear(&self, connection_id: PageConnectionId, id: u64) -> bool {
        let (reply, receiver) = sync_channel(1);
        self.shared.submit(TimerCommand::Clear {
            connection_id,
            id,
            reply,
        });
        receiver.recv().unwrap_or(false)
    }

    /// 页面连接断开时清理其绑定的全部定时器。
    pub fn clear_connection(&self, connection_id: PageConnectionId) {
        self.shared
            .submit(TimerCommand::ClearConnection(connection_id));
    }

    /// 插件实例终止时清理该实例域的全部定时器。
    pub fn clear_instance(&self, domain: &str) {
        self.shared
            .submit(TimerCommand::ClearInstance(domain.to_string()));
    }
}

impl Drop for TimerService {
    fn drop(&mut self) {
        self.shared.shutdown.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
    }
}

// 计时线程主循环：独占队列，先处理命令信箱，再等待最近到期点或心跳后收集到期项。
fn worker_loop(shared: Arc<TimerShared>) {
    let mut queue = TimerQueue::new();
    loop {
        if shared.shutdown.load(Ordering::SeqCst) {
            break;
        }
        for command in shared.take_commands() {
            apply_command(command, &mut queue);
        }
        let wait = queue.next_wait_ms(
            shared.clock.continuous_now_ms(),
            now_unix_ms(),
            HEARTBEAT_WAIT_MS,
        );
        if wait > 0 {
            {
                let commands = lock_recover(&shared.commands);
                // 等待期间有新命令到达或超时都会醒来；等待与判空在同一把锁下，避免丢唤醒。
                if commands.is_empty() {
                    let _ = shared
                        .wake
                        .wait_timeout(commands, Duration::from_millis(wait));
                }
            }
            if shared.shutdown.load(Ordering::SeqCst) {
                break;
            }
            // 被新命令唤醒时先回顶部执行命令并重算到期点，避免取消命令尚未生效时抢先触发旧定时器。
            let has_commands = {
                let commands = lock_recover(&shared.commands);
                !commands.is_empty()
            };
            if has_commands {
                continue;
            }
        }
        // 每次醒来都重新采样时钟：休眠或改时间后的错峰会在 collect_due 中合并。
        let fires = queue.collect_due(shared.clock.continuous_now_ms(), now_unix_ms());
        for fire in fires {
            if shared.fire_sender.send(fire).is_err() {
                return;
            }
        }
    }
}

// 执行一条命令信封并回发结果；无回复通道的清理命令直接执行。
fn apply_command(command: TimerCommand, queue: &mut TimerQueue) {
    match command {
        TimerCommand::Register(command) => {
            let result = queue.register(
                command.connection_id,
                command.workspace_id,
                command.plugin_id,
                &command.domain,
                command.id,
                command.kind,
                command.now_continuous_ms,
                command.now_wall_ms,
            );
            let _ = command.reply.send(result);
        }
        TimerCommand::RegisterInternal {
            domain,
            id,
            kind,
            now_continuous_ms,
            now_wall_ms,
            reply,
        } => {
            let result = queue.register_internal(&domain, id, kind, now_continuous_ms, now_wall_ms);
            let _ = reply.send(result);
        }
        TimerCommand::Clear {
            connection_id,
            id,
            reply,
        } => {
            let removed = queue.clear(connection_id, id);
            let _ = reply.send(removed);
        }
        TimerCommand::ClearConnection(connection_id) => {
            queue.clear_connection(connection_id);
        }
        TimerCommand::ClearInstance(domain) => {
            queue.clear_instance(&domain);
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::TimerKind;
    use super::TimerService;
    use crate::contract::PageConnectionId;
    use crate::contract::PluginId;
    use crate::contract::WorkspaceId;
    use crate::runtime::ports::FallbackClockPort;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::sync::mpsc::error::TryRecvError;

    // 覆盖：一次性定时器到点触发一次后自动移除，非法周期在注册时直接报错。
    #[test]
    fn after_timer_fires_once() -> anyhow::Result<()> {
        let clock = Arc::new(FallbackClockPort);
        let (service, mut receiver) = TimerService::start(clock)?;
        let workspace = WorkspaceId::parse("w-00")?;
        let plugin = PluginId::parse("local.alpha")?;
        assert!(
            service
                .register(
                    PageConnectionId(1),
                    workspace.clone(),
                    plugin.clone(),
                    "domain-alpha",
                    6,
                    TimerKind::Every { ms: 0 },
                )
                .is_err()
        );
        service.register(
            PageConnectionId(1),
            workspace,
            plugin,
            "domain-alpha",
            7,
            TimerKind::After { ms: 5 },
        )?;
        let fire = receiver
            .blocking_recv()
            .ok_or_else(|| anyhow::anyhow!("missing timer fire"))?;
        assert_eq!(fire.id, 7);
        assert_eq!(fire.domain, "domain-alpha");
        std::thread::sleep(Duration::from_millis(30));
        assert!(matches!(receiver.try_recv(), Err(TryRecvError::Empty)));
        Ok(())
    }

    // 覆盖：取消命令与实例清理命令都会阻止已取消的定时器继续触发。
    #[test]
    fn clear_commands_remove_timers() -> anyhow::Result<()> {
        let clock = Arc::new(FallbackClockPort);
        let (service, mut receiver) = TimerService::start(clock)?;
        let workspace = WorkspaceId::parse("w-00")?;
        let plugin = PluginId::parse("local.alpha")?;
        service.register(
            PageConnectionId(1),
            workspace.clone(),
            plugin.clone(),
            "domain-alpha",
            1,
            TimerKind::Every { ms: 20 },
        )?;
        assert!(service.clear(PageConnectionId(1), 1));
        assert!(!service.clear(PageConnectionId(1), 1));
        service.register(
            PageConnectionId(2),
            workspace,
            plugin,
            "domain-beta",
            2,
            TimerKind::Every { ms: 150 },
        )?;
        service.clear_instance("domain-beta");
        // 追加一条同步清理命令作为顺序栅栏，确保实例清理已执行后再等待验证。
        assert!(!service.clear(PageConnectionId(2), 999));
        // 清理命令生效前可能已到点投递一次，先排空旧触发，再验证清理后不再产生新触发。
        while receiver.try_recv().is_ok() {}
        std::thread::sleep(Duration::from_millis(200));
        assert!(matches!(receiver.try_recv(), Err(TryRecvError::Empty)));
        Ok(())
    }
}
