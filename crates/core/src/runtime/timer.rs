//! 宿主唯一计时服务：后台线程维护 `TimerQueue`，Condvar 等待最近到期点并每秒心跳采样时钟。

use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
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

use crate::runtime::ports::ClockPort;

/// 心跳唤醒上限：即使没有近期到期项，也每秒醒一次采样时钟，发现休眠或系统时间调整。
const HEARTBEAT_WAIT_MS: u64 = 1000;

/// 后台线程共享状态：队列、唤醒条件变量、回调用通道、时钟端口与退出标记。
struct TimerShared {
    queue: Mutex<TimerQueue>,
    wake: Condvar,
    fire_sender: UnboundedSender<TimerFire>,
    clock: Arc<dyn ClockPort>,
    shutdown: AtomicBool,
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
            queue: Mutex::new(TimerQueue::new()),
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

    /// 注册定时器并唤醒调度线程重新计算等待时间。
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
        let now_continuous = self.shared.clock.continuous_now_ms();
        let now_wall = now_unix_ms();
        {
            let mut queue = self
                .shared
                .queue
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            queue.register(
                connection_id,
                workspace_id,
                plugin_id,
                domain,
                id,
                kind,
                now_continuous,
                now_wall,
            )?;
        }
        self.shared.wake.notify_all();
        Ok(())
    }

    /// 注册宿主内部定时任务并唤醒调度线程；与插件定时器共用同一队列与心跳。
    pub fn register_internal(&self, domain: &str, id: u64, kind: TimerKind) -> anyhow::Result<()> {
        let now_continuous = self.shared.clock.continuous_now_ms();
        let now_wall = now_unix_ms();
        {
            let mut queue = self
                .shared
                .queue
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            queue.register_internal(domain, id, kind, now_continuous, now_wall)?;
        }
        self.shared.wake.notify_all();
        Ok(())
    }

    /// 取消指定连接上的定时器；不存在时返回 `false`。
    pub fn clear(&self, connection_id: PageConnectionId, id: u64) -> bool {
        let removed = {
            let mut queue = self
                .shared
                .queue
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            queue.clear(connection_id, id)
        };
        if removed {
            self.shared.wake.notify_all();
        }
        removed
    }

    /// 页面连接断开时清理其绑定的全部定时器。
    pub fn clear_connection(&self, connection_id: PageConnectionId) {
        {
            let mut queue = self
                .shared
                .queue
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            queue.clear_connection(connection_id);
        }
        self.shared.wake.notify_all();
    }

    /// 插件实例终止时清理该实例域的全部定时器。
    pub fn clear_instance(&self, domain: &str) {
        {
            let mut queue = self
                .shared
                .queue
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            queue.clear_instance(domain);
        }
        self.shared.wake.notify_all();
    }
}

impl Drop for TimerService {
    fn drop(&mut self) {
        self.shared.shutdown.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
    }
}

// 后台计时线程主循环：有到期项立即收集，否则最多等待心跳上限后重新采样时钟。
fn worker_loop(shared: Arc<TimerShared>) {
    loop {
        if shared.shutdown.load(Ordering::SeqCst) {
            break;
        }
        let fires = {
            let mut queue = shared
                .queue
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let wait = queue.next_wait_ms(
                shared.clock.continuous_now_ms(),
                now_unix_ms(),
                HEARTBEAT_WAIT_MS,
            );
            if wait > 0 {
                let waited = shared.wake.wait_timeout(queue, Duration::from_millis(wait));
                let (guard, _timeout) = match waited {
                    Ok(value) => value,
                    Err(poisoned) => poisoned.into_inner(),
                };
                queue = guard;
                if shared.shutdown.load(Ordering::SeqCst) {
                    break;
                }
            }
            // 每次醒来都重新采样时钟：休眠或改时间后的错峰会在 collect_due 中合并。
            queue.collect_due(shared.clock.continuous_now_ms(), now_unix_ms())
        };
        for fire in fires {
            if shared.fire_sender.send(fire).is_err() {
                return;
            }
        }
    }
}
