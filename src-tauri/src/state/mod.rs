//! 宿主共享状态：内存令牌表、页面连接、订阅表、工作区运行时与日志。
//!
//! 状态分散在 `host_events`（宿主连接与广播）和 `tests`（单元测试）子模块中维护。

mod host_events;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use cogx_core::CogxError;
use cogx_core::GlobalSettingsStore;
use cogx_core::HostScope;
use cogx_core::MountSourceRegistry;
use cogx_core::RateDecision;
use cogx_core::RateKey;
use cogx_core::RateLimiter;
use cogx_core::RateRule;
use cogx_core::Token;
use cogx_core::TokenTable;
use cogx_core::WindowKind;
use cogx_core::WorkspaceRegistry;
use cogx_core::bus::EventBus;
use cogx_core::contract::AuthRecord;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::InstanceState;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginFault;
use cogx_core::contract::PluginFaultKind;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMeta;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginName;
use cogx_core::contract::SourceId;
use cogx_core::contract::WorkspaceDataView;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::TokenIdentity;
use cogx_core::liveness::HeartbeatTracker;
use cogx_core::plugin_domain;
use cogx_core::time::now_unix_ms;
use tokio::sync::mpsc::UnboundedSender;

use crate::log::JsonlLogger;
use crate::notify::NotificationRecord;
use crate::notify::PendingConfirm;
use crate::window::WindowRequest;
use crate::workspace::WorkspaceRuntime;

/// 一条页面连接的发送句柄：WS 任务从通道读出已编码的二进制帧并发送。
#[derive(Debug, Clone)]
pub struct ConnectionHandle {
    /// 无界发送端；业务层只投递字节帧，不关心底层 socket 状态。
    pub sender: UnboundedSender<Vec<u8>>,
}

/// 本地登记实例的返回信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredInstance {
    /// 插件域，同时是令牌表的辅助索引键。
    pub domain: String,
    /// 实例启动时间（Unix 毫秒）。
    pub started_at: i64,
    /// 本次代际的插件令牌。
    pub token: Token,
}

/// 一条宿主页面连接的登记：所属窗口标签与由令牌推导的作用域。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HostConnection {
    /// 页面连接编号。
    pub(crate) connection_id: PageConnectionId,
    /// 所属窗口标签；无窗口环境测试令牌可为空。
    pub(crate) window_label: Option<String>,
    /// 宿主 API 作用域，用于校验方法并过滤广播。
    pub(crate) scope: HostScope,
}

/// 插件域对应的静态资源目录与 `index.html` 元数据。
#[derive(Debug, Clone)]
pub struct PluginAsset {
    /// 插件根目录，用于静态资源服务。
    pub directory: PathBuf,
    /// 扫描时解析好的元数据，直接写入引导数据。
    pub meta: PluginMeta,
}

/// 出网 fetch 并发限制常量：单实例并发 8、单实例排队 32、全局并发 64。
const FETCH_GLOBAL_LIMIT: usize = 64;
const FETCH_PLUGIN_LIMIT: usize = 8;
const FETCH_QUEUE_LIMIT: usize = 32;

// 单个插件的出网并发闸门：信号量控制并发数，等待计数控制排队上限。
struct PluginFetchGate {
    semaphore: Arc<tokio::sync::Semaphore>,
    waiting: Arc<AtomicUsize>,
}

/// 全部插件共享的出网并发闸门集合。
pub(crate) struct FetchLimits {
    global: Arc<tokio::sync::Semaphore>,
    plugins: HashMap<(WorkspaceId, PluginId), PluginFetchGate>,
}

impl Default for FetchLimits {
    fn default() -> Self {
        Self {
            global: Arc::new(tokio::sync::Semaphore::new(FETCH_GLOBAL_LIMIT)),
            plugins: HashMap::new(),
        }
    }
}

/// 出网请求许可：持有期间占用一个插件名额与一个全局名额，Drop 时自动释放。
pub(crate) struct FetchPermit {
    _plugin: tokio::sync::OwnedSemaphorePermit,
    _global: tokio::sync::OwnedSemaphorePermit,
}

// 排队计数守卫：进入等待时加一，拿到许可或取消时减一。
struct FetchWaitingGuard {
    waiting: Arc<AtomicUsize>,
}

impl FetchWaitingGuard {
    fn new(waiting: Arc<AtomicUsize>) -> Self {
        waiting.fetch_add(1, Ordering::SeqCst);
        Self { waiting }
    }

    fn count(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }
}

impl Drop for FetchWaitingGuard {
    fn drop(&mut self) {
        self.waiting.fetch_sub(1, Ordering::SeqCst);
    }
}

/// 宿主共享状态：内存令牌表、页面连接表、订阅表、工作区运行时与日志。
pub struct ServerState {
    /// 本地服务实际监听端口，用于 Host 校验与引导数据地址拼接。
    pub(crate) port: u16,
    /// 内存令牌表：以令牌为键统一管理宿主窗口与插件实例的身份、生命周期与授权快照。
    pub(crate) tokens: Mutex<TokenTable>,
    /// 页面连接编号到发送句柄的映射。
    pub(crate) connections: Mutex<HashMap<PageConnectionId, ConnectionHandle>>,
    /// 事件订阅表；连接断开或实例结束时按连接清理。
    pub(crate) bus: Mutex<EventBus>,
    /// 顶层插件页面连接的心跳状态；只做纯状态计算。
    pub(crate) liveness: Mutex<HeartbeatTracker>,
    /// 故障事件出口；窗口层监听后弹窗让用户选择关闭/重启。
    pub(crate) fault_sender: Mutex<Option<UnboundedSender<PluginFault>>>,
    /// 插件域到目录与元数据的统一映射；只在实例运行期间存在。
    pub(crate) plugin_assets: RwLock<HashMap<String, PluginAsset>>,
    /// 全局工作区登记表的内存镜像。
    pub(crate) workspace_registry: Mutex<WorkspaceRegistry>,
    /// 已打开工作区的运行时；键为工作区短 ID。
    pub(crate) workspaces: RwLock<HashMap<WorkspaceId, Arc<WorkspaceRuntime>>>,
    /// 当前已登记的宿主页面连接，用于按作用域广播宿主状态变化。
    pub(crate) host_connections: Mutex<HashMap<PageConnectionId, HostConnection>>,
    /// 窗口操作请求出口；测试或无窗口环境下为空。
    pub(crate) window_requests: Mutex<Option<UnboundedSender<WindowRequest>>>,
    /// 新实例 ready 握手超时秒数；为 0 时不看护。
    pub(crate) ready_timeout_secs: u64,
    /// 宿主页静态资源根目录。
    pub(crate) host_root: PathBuf,
    /// 注入脚本内容，按请求直接返回给插件域。
    pub(crate) inject_script: String,
    /// 源码导入上传缓存根目录（`~/.cogx_global/cache/import`），不写工作区。
    pub(crate) import_root: PathBuf,
    /// 上传会话 `meta.json` 读改写锁，避免并发上传互相覆盖状态。
    pub(crate) upload_meta_lock: Mutex<()>,
    /// JSONL 日志写入器。
    pub(crate) logger: JsonlLogger,
    /// 页面连接编号自增计数器。
    pub(crate) next_connection_id: AtomicU64,
    /// 宿主唯一计时服务；单元测试直接构造状态时可为空。
    pub(crate) timers: Option<Arc<crate::timer::TimerService>>,
    /// 全局设置存储（`settings.json`）。
    pub(crate) settings: GlobalSettingsStore,
    /// 全局缓存根目录（`~/.cogx_global/cache`）。
    pub(crate) cache_root: PathBuf,
    /// 启动流程计算出的“是否打开控制中心”标记，供窗口层初始化使用。
    pub(crate) startup_show_control: AtomicBool,
    /// 数据管理磁盘统计缓存；按工作区保存最近一次异步统计结果。
    pub(crate) data_cache: RwLock<HashMap<WorkspaceId, WorkspaceDataView>>,
    /// 插件 API 限流状态（notify / confirm 等）。
    pub(crate) rate_limiter: Mutex<RateLimiter>,
    /// 出网 fetch 并发闸门：单实例并发 8、排队 32，全局并发 64。
    pub(crate) fetch_limits: Mutex<FetchLimits>,
    /// 尚未点击或自动消失的通知记录；键为通知编号。
    pub(crate) notifications: Mutex<HashMap<String, NotificationRecord>>,
    /// 等待用户应答的确认请求；键为请求编号。
    pub(crate) pending_confirms: Mutex<HashMap<String, PendingConfirm>>,
    /// 通知与确认窗口编号自增计数器。
    pub(crate) next_notification_id: AtomicU64,
    /// 全局挂载源登记表。
    pub(crate) mount_sources: Arc<MountSourceRegistry>,
    /// Tauri 应用句柄；测试或无窗口环境为空。
    pub(crate) app_handle: Option<tauri::AppHandle>,
}

impl ServerState {
    /// 生成下一个页面连接编号，从 1 开始单调递增。
    pub fn next_connection_id(&self) -> PageConnectionId {
        let value = self.next_connection_id.fetch_add(1, Ordering::SeqCst);
        PageConnectionId(value + 1)
    }

    /// 登记一条页面连接并返回发送通道；WS 与 IPC 传输层共用同一套连接编号与字节帧通道。
    pub fn register_connection(
        &self,
    ) -> (
        PageConnectionId,
        UnboundedSender<Vec<u8>>,
        tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>,
    ) {
        let connection_id = self.next_connection_id();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
        {
            let mut connections = match self.connections.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            connections.insert(connection_id, ConnectionHandle { sender: tx.clone() });
        }
        (connection_id, tx, rx)
    }

    /// 登记本地插件实例（测试或内部辅助）：使用默认未授权记录。
    pub fn register_local_instance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_name: &PluginName,
        mode: PluginMode,
        window_label: String,
    ) -> anyhow::Result<RegisteredInstance> {
        self.register_instance(
            workspace_id,
            &SourceId::local(),
            plugin_name,
            mode,
            window_label,
            AuthRecord::default(),
        )
    }

    /// 登记任意来源（本地或挂载源）的插件实例：令牌项写入身份、生命周期与授权快照。
    pub fn register_instance(
        &self,
        workspace_id: &WorkspaceId,
        source: &SourceId,
        plugin_name: &PluginName,
        mode: PluginMode,
        window_label: String,
        auth: AuthRecord,
    ) -> anyhow::Result<RegisteredInstance> {
        let domain = plugin_domain(plugin_name, source, workspace_id);
        let started_at = now_unix_ms();
        let identity = TokenIdentity::plugin(
            workspace_id.clone(),
            source.clone(),
            plugin_name.clone(),
            mode,
            window_label,
        )
        .into_instance(started_at, auth);
        let token = {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.issue(identity)?
        };
        Ok(RegisteredInstance {
            domain,
            started_at,
            token,
        })
    }

    /// 统一的实例结束清理：先清运行时状态并落盘日志，最后吊销令牌项。
    ///
    /// `expected_token` 为 Some 时只有当前域实例仍是该令牌代际才结束；
    /// `require_loading` 为 true 时只在实例仍是 loading 阶段才结束。
    pub fn terminate_instance<F>(
        &self,
        domain: &str,
        expected_token: Option<&Token>,
        require_loading: bool,
        log_before_revoke: F,
    ) -> Option<TokenIdentity>
    where
        F: FnOnce(&TokenIdentity),
    {
        let (token, removed) = {
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let (token, entry) = tokens.find_by_domain(domain)?;
            let token_ok = match expected_token {
                Some(expected) => expected == &token,
                None => true,
            };
            let stage_ok = !require_loading
                || entry.state.unwrap_or(InstanceState::Loading) == InstanceState::Loading;
            if !token_ok || !stage_ok {
                return None;
            }
            (token, entry)
        };
        {
            let mut assets = match self.plugin_assets.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            assets.remove(domain);
        }
        for connection in &removed.page_connections {
            {
                let mut bus = match self.bus.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                bus.remove_connection(*connection);
            }
            {
                let mut liveness = match self.liveness.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                liveness.remove(*connection);
            }
            {
                let mut connections = match self.connections.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                connections.remove(connection);
            }
        }
        // 数据与日志先落盘，令牌作为身份根基最后吊销。
        log_before_revoke(&removed);
        {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.remove_by_domain(domain);
            tokens.revoke(&token);
        }
        // 定时器绑定页面连接，实例结束时按实例域兜底清理一次。
        if let Some(timers) = &self.timers {
            timers.clear_instance(domain);
        }
        // 实例结束：挂起的确认统一按取消处理并通知窗口层关闭，同时清空限流窗口。
        if let (Some(workspace_id), Some(plugin_id)) =
            (removed.workspace_id.as_ref(), removed.plugin_id())
        {
            self.cancel_confirms_for_instance(workspace_id, &plugin_id);
            self.clear_rate_limits(workspace_id, &plugin_id);
            self.release_fetch_limit(workspace_id, &plugin_id);
            // 最后一个实例结束后，若工作区已无归属窗口则自动卸载运行时。
            self.unload_workspace_if_idle(workspace_id);
        }
        Some(removed)
    }

    /// 记录启动流程计算出的控制中心显示标记。
    pub fn set_startup_show_control(&self, value: bool) {
        self.startup_show_control.store(value, Ordering::SeqCst);
    }

    /// 启动时是否应显示控制中心窗口。
    pub fn should_open_startup_control(&self) -> bool {
        self.startup_show_control.load(Ordering::SeqCst)
    }

    /// 生成新的通知或确认窗口编号，用于窗口标签与前端回调定位。
    pub fn next_notification_id(&self) -> String {
        let value = self.next_notification_id.fetch_add(1, Ordering::SeqCst);
        format!("n-{}", value + 1)
    }

    /// 当前配置是否接入了窗口层（测试或无窗口环境为 false）。
    pub(crate) fn has_window_layer(&self) -> bool {
        let guard = match self.window_requests.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.is_some()
    }

    /// 检查一次插件 API 调用是否触发限流，并维护窗口计数。
    pub(crate) fn check_rate_limit(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        method: &str,
        rule: RateRule,
    ) -> RateDecision {
        let key = RateKey::new(workspace_id, plugin_id, method);
        let mut limiter = match self.rate_limiter.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        limiter.check(key, now_unix_ms(), rule)
    }

    // 清空指定实例的限流窗口计数。
    fn clear_rate_limits(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        let mut limiter = match self.rate_limiter.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        limiter.clear_instance(workspace_id, plugin_id);
    }

    /// 登记一条待点击通知的原始数据。
    pub(crate) fn remember_notification(&self, id: String, record: NotificationRecord) {
        let mut notifications = match self.notifications.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        notifications.insert(id, record);
    }

    /// 取出并移除一条通知记录；不存在返回 None。
    pub(crate) fn take_notification(&self, id: &str) -> Option<NotificationRecord> {
        let mut notifications = match self.notifications.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        notifications.remove(id)
    }

    /// 移除一条通知记录（不触发点击回调）。
    pub(crate) fn forget_notification(&self, id: &str) {
        let mut notifications = match self.notifications.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        notifications.remove(id);
    }

    /// 登记一个挂起的确认请求。
    pub(crate) fn insert_pending_confirm(&self, request_id: String, pending: PendingConfirm) {
        let mut confirms = match self.pending_confirms.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        confirms.insert(request_id, pending);
    }

    /// 响应确认请求：移除挂起项并向等待中的插件请求发送结果；返回是否找到了挂起项。
    pub(crate) fn resolve_pending_confirm(&self, request_id: &str, confirmed: bool) -> bool {
        let pending = {
            let mut confirms = match self.pending_confirms.lock() {
                Ok(value) => value,
                Err(poisoned) => poisoned.into_inner(),
            };
            confirms.remove(request_id)
        };
        let Some(pending) = pending else {
            return false;
        };
        let _ = pending.sender.send(confirmed);
        true
    }

    /// 窗口被关闭（点 X 或销毁）时按取消处理挂起确认；已应答的请求不再处理。
    pub(crate) fn cancel_pending_confirm(&self, request_id: &str) {
        let _ = self.resolve_pending_confirm(request_id, false);
    }

    // 实例结束时：把该实例的挂起确认全部按取消处理并关闭对应窗口。
    fn cancel_confirms_for_instance(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        let mut removed: Vec<PendingConfirm> = Vec::new();
        let mut request_ids: Vec<String> = Vec::new();
        {
            let mut confirms = match self.pending_confirms.lock() {
                Ok(value) => value,
                Err(poisoned) => poisoned.into_inner(),
            };
            let keys: Vec<String> = confirms.keys().cloned().collect();
            for key in keys {
                let matched = match confirms.get(&key) {
                    Some(pending) => {
                        &pending.workspace_id == workspace_id && &pending.plugin_id == plugin_id
                    }
                    None => false,
                };
                if matched && let Some(pending) = confirms.remove(&key) {
                    removed.push(pending);
                    request_ids.push(key);
                }
            }
        }
        for pending in removed {
            let _ = pending.sender.send(false);
        }
        for request_id in request_ids {
            self.request_window(WindowRequest::CloseConfirm { request_id });
        }
    }

    /// 查内存令牌表识别请求身份；令牌缺失或格式不对都返回 None。
    pub fn authenticate(&self, token_text: &str) -> Option<TokenIdentity> {
        let token = match Token::parse(token_text) {
            Ok(value) => value,
            Err(_) => return None,
        };
        let table = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        table.lookup(&token)
    }

    /// 为宿主窗口签发令牌：同标签且身份一致时直接复用，身份不一致时吊销旧令牌后重新签发。
    ///
    /// 窗口销毁时由 `revoke_host_window` 按标签吊销；这里保证同一窗口标签永远只对应一个有效令牌。
    pub fn ensure_host_window_token(
        &self,
        window_label: &str,
        kind: WindowKind,
        workspace_id: Option<WorkspaceId>,
        subject_id: Option<String>,
    ) -> anyhow::Result<Token> {
        let identity =
            TokenIdentity::host_window(window_label.to_string(), kind, workspace_id, subject_id);
        let mut stale_token: Option<Token> = None;
        let token = {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Some((existing_token, current)) = tokens.lookup_by_label(window_label) {
                let same_identity = current.window_kind == identity.window_kind
                    && current.workspace_id == identity.workspace_id
                    && current.subject_id == identity.subject_id;
                if same_identity {
                    return Ok(existing_token);
                }
                tokens.revoke(&existing_token);
                stale_token = Some(existing_token);
            }
            tokens.issue(identity)?
        };
        if stale_token.is_some() {
            self.cleanup_host_window_connections(window_label);
        }
        Ok(token)
    }

    /// 按窗口标签查宿主窗口令牌；不存在返回 None。
    pub fn host_window_token(&self, window_label: &str) -> Option<Token> {
        let tokens = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.token_for_label(window_label)
    }

    /// 按窗口标签查宿主窗口令牌与条目；页面路由注入引导数据前用于校验域归属。
    pub fn host_window_identity(&self, window_label: &str) -> Option<(Token, TokenIdentity)> {
        let tokens = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.lookup_by_label(window_label)
    }

    /// 吊销宿主窗口令牌并清理该窗口名下的宿主连接记录；窗口销毁时调用。
    pub fn revoke_host_window(&self, window_label: &str) -> Option<Token> {
        let token = {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let token = tokens.token_for_label(window_label)?;
            tokens.revoke(&token);
            token
        };
        self.cleanup_host_window_connections(window_label);
        Some(token)
    }

    // 清理指定窗口标签名下的宿主连接；令牌已在调用前吊销。
    fn cleanup_host_window_connections(&self, window_label: &str) {
        let connection_ids: Vec<PageConnectionId> = {
            let connections = match self.host_connections.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let mut ids: Vec<PageConnectionId> = Vec::new();
            for item in connections.values() {
                if item.window_label.as_deref() == Some(window_label) {
                    ids.push(item.connection_id);
                }
            }
            ids
        };
        for connection_id in connection_ids {
            self.cleanup_connection(connection_id);
        }
    }

    /// 清理一条连接上的全部运行时记录：宿主登记、连接句柄、订阅、心跳、定时器与实例连接。
    pub(crate) fn cleanup_connection(&self, connection_id: PageConnectionId) {
        self.remove_host_connection(connection_id);
        if let Some(timers) = &self.timers {
            timers.clear_connection(connection_id);
        }
        {
            let mut connections = match self.connections.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            connections.remove(&connection_id);
        }
        {
            let mut bus = match self.bus.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            bus.remove_connection(connection_id);
        }
        {
            let mut liveness = match self.liveness.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            liveness.remove(connection_id);
        }
        {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.detach_connection(connection_id);
        }
    }

    /// 指定工作区是否仍有存活的宿主窗口令牌（工作区主窗或分屏预设窗）。
    pub(crate) fn has_live_workspace_windows(&self, workspace_id: &WorkspaceId) -> bool {
        let table = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for entry in table.all_entries() {
            if !entry.is_host_window() {
                continue;
            }
            let is_workspace_window = matches!(
                entry.window_kind,
                Some(WindowKind::Workspace | WindowKind::Presets)
            );
            if is_workspace_window && entry.workspace_id.as_ref() == Some(workspace_id) {
                return true;
            }
        }
        false
    }

    /// 指定工作区是否还有运行中的插件实例（含 Dock 与 Solo）。
    pub(crate) fn has_running_instances(&self, workspace_id: &WorkspaceId) -> bool {
        let table = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for entry in table.plugin_instances() {
            if entry.workspace_id.as_ref() == Some(workspace_id) {
                return true;
            }
        }
        false
    }

    /// 获取一个出网 fetch 许可：单实例超过 8 个并发时排队，排队超过 32 或全局超过 64 时返回 RATE_LIMITED。
    pub(crate) async fn acquire_fetch_permit(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<FetchPermit> {
        let (plugin_gate, global) = {
            let mut limits = match self.fetch_limits.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let global = Arc::clone(&limits.global);
            let entry = limits
                .plugins
                .entry((workspace_id.clone(), plugin_id.clone()))
                .or_insert_with(|| PluginFetchGate {
                    semaphore: Arc::new(tokio::sync::Semaphore::new(FETCH_PLUGIN_LIMIT)),
                    waiting: Arc::new(AtomicUsize::new(0)),
                });
            (
                PluginFetchGate {
                    semaphore: Arc::clone(&entry.semaphore),
                    waiting: Arc::clone(&entry.waiting),
                },
                global,
            )
        };
        let plugin_permit = match Arc::clone(&plugin_gate.semaphore).try_acquire_owned() {
            Ok(permit) => permit,
            Err(_) => {
                let guard = FetchWaitingGuard::new(Arc::clone(&plugin_gate.waiting));
                if guard.count() > FETCH_QUEUE_LIMIT {
                    return Err(
                        CogxError::new(ErrorCode::RateLimited, "fetch queue is full").into(),
                    );
                }
                Arc::clone(&plugin_gate.semaphore)
                    .acquire_owned()
                    .await
                    .map_err(|_| CogxError::internal("fetch limiter closed"))?
            }
        };
        let global_permit = match global.try_acquire_owned() {
            Ok(permit) => permit,
            Err(_) => {
                return Err(CogxError::new(
                    ErrorCode::RateLimited,
                    "global fetch concurrency limit reached",
                )
                .into());
            }
        };
        Ok(FetchPermit {
            _plugin: plugin_permit,
            _global: global_permit,
        })
    }

    // 实例结束时移除该插件的出网闸门记录，避免长期运行残留。
    fn release_fetch_limit(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        let mut limits = match self.fetch_limits.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        limits
            .plugins
            .remove(&(workspace_id.clone(), plugin_id.clone()));
    }

    /// 把最新授权记录同步到运行中插件的令牌项；插件未运行时返回 false。
    pub fn update_plugin_auth(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        auth: AuthRecord,
    ) -> bool {
        let mut tokens = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.update_auth(workspace_id, plugin_id, auth)
    }

    /// 是否接入了真实 Tauri 窗口层；自动卸载工作区只在有窗口层时启用。
    pub(crate) fn has_tauri_window_layer(&self) -> bool {
        self.app_handle.is_some()
    }

    /// 记录插件故障并通知窗口层：只提示用户，不自动关闭或重启插件。
    pub fn report_fault(
        &self,
        kind: PluginFaultKind,
        workspace_id: WorkspaceId,
        plugin_id: PluginId,
        domain: String,
        message: &str,
    ) {
        let kind_text = match kind {
            PluginFaultKind::ReadyTimeout => "READY_TIMEOUT",
            PluginFaultKind::HeartbeatTimeout => "HEARTBEAT_TIMEOUT",
        };
        self.logger.log_system(
            "error",
            Some(&workspace_id),
            Some(&plugin_id),
            "plugin.fault",
            kind_text,
            Some(message),
        );
        let sender = {
            let guard = match self.fault_sender.lock() {
                Ok(value) => value,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.clone()
        };
        if let Some(sender) = sender {
            let _ = sender.send(PluginFault {
                kind,
                workspace_id,
                plugin_id,
                domain,
                message: message.to_string(),
            });
        }
    }

    /// 向指定页面连接投递一条已编码的二进制帧。
    pub fn send_frame(&self, connection: PageConnectionId, bytes: Vec<u8>) -> bool {
        let sender = {
            let connections = match self.connections.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match connections.get(&connection) {
                Some(handle) => handle.sender.clone(),
                None => return false,
            }
        };
        sender.send(bytes).is_ok()
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
