use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use cogx_core::GlobalSettingsStore;
use cogx_core::MountSourceRegistry;
use cogx_core::RateDecision;
use cogx_core::RateKey;
use cogx_core::RateLimiter;
use cogx_core::RateRule;
use cogx_core::RunningInstance;
use cogx_core::Token;
use cogx_core::TokenTable;
use cogx_core::WindowKind;
use cogx_core::WorkspaceRegistry;
use cogx_core::bus::EventBus;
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
use cogx_core::identity::InstanceTable;
use cogx_core::identity::TokenIdentity;
use cogx_core::liveness::HeartbeatTracker;
use cogx_core::plugin_domain;
use cogx_core::time::now_unix_ms;
use tokio::sync::mpsc::UnboundedSender;

use crate::host::scope::HostScope;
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
    /// 插件域，同时是实例表键。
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

/// 宿主共享状态：实例表、令牌表、页面连接表、订阅表、工作区运行时与日志。
pub struct ServerState {
    /// 本地服务实际监听端口，用于 Host 校验与引导数据地址拼接。
    pub(crate) port: u16,
    /// 宿主窗口令牌登记：窗口标签到令牌的映射，窗口销毁时按标签吊销。
    pub(crate) host_windows: Mutex<HashMap<String, Token>>,
    /// 令牌内存表：鉴权与身份识别的唯一入口。
    pub(crate) tokens: Mutex<TokenTable>,
    /// 运行实例表：以插件域为唯一键。
    pub(crate) instances: Mutex<InstanceTable>,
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
    /// 源码导入上传缓存根目录（`~/.cogx_global/cache/import`）。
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

    /// 登记本地插件实例：令牌进表、实例表按域占位。
    ///
    /// `token_ready` 是纯内存动作，任务要求足够快，不写启动日志。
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
        )
    }

    /// 登记任意来源（本地或挂载源）的插件实例：令牌进表、实例表按域占位。
    pub fn register_instance(
        &self,
        workspace_id: &WorkspaceId,
        source: &SourceId,
        plugin_name: &PluginName,
        mode: PluginMode,
        window_label: String,
    ) -> anyhow::Result<RegisteredInstance> {
        let domain = plugin_domain(plugin_name, source, workspace_id);
        let identity = TokenIdentity::plugin(
            workspace_id.clone(),
            source.clone(),
            plugin_name.clone(),
            mode,
            window_label.clone(),
        );
        let token = {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.issue(identity)?
        };
        let started_at = now_unix_ms();
        let instance = RunningInstance::new(
            workspace_id.clone(),
            source.clone(),
            plugin_name.clone(),
            mode,
            window_label,
            token.clone(),
            started_at,
        );
        let register_result = {
            let mut instances = match self.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            instances.register(instance)
        };
        if let Err(error) = register_result {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.revoke(&token);
            return Err(error);
        }
        Ok(RegisteredInstance {
            domain,
            started_at,
            token,
        })
    }

    /// 统一的实例结束清理：先清运行时状态并落盘日志，最后吊销令牌。
    ///
    /// `expected_token` 为 Some 时只有当前域实例仍是该令牌代际才结束；
    /// `require_loading` 为 true 时只在实例仍是 loading 阶段才结束（超时看护）。
    pub fn terminate_instance<F>(
        &self,
        domain: &str,
        expected_token: Option<&Token>,
        require_loading: bool,
        log_before_revoke: F,
    ) -> Option<RunningInstance>
    where
        F: FnOnce(&RunningInstance),
    {
        let removed = {
            let mut instances = match self.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let matched = match instances.lookup_by_domain(domain) {
                Some(instance) => {
                    let token_ok = match expected_token {
                        Some(token) => &instance.token == token,
                        None => true,
                    };
                    let stage_ok = !require_loading || instance.state == InstanceState::Loading;
                    token_ok && stage_ok
                }
                None => false,
            };
            if !matched {
                return None;
            }
            instances.remove_by_domain(domain)
        };
        let removed = removed?;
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
            tokens.revoke(&removed.token);
        }
        // 定时器绑定页面连接，实例结束时按实例域兜底清理一次。
        if let Some(timers) = &self.timers {
            timers.clear_instance(domain);
        }
        // 实例结束：挂起的确认统一按取消处理并通知窗口层关闭，同时清空限流窗口。
        self.cancel_confirms_for_instance(&removed.workspace_id, &removed.plugin_id);
        self.clear_rate_limits(&removed.workspace_id, &removed.plugin_id);
        // 最后一个实例结束后，若工作区已无归属窗口则自动卸载运行时。
        self.unload_workspace_if_idle(&removed.workspace_id);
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
    pub fn authenticate(&self, token_text: &str) -> Option<std::sync::Arc<TokenIdentity>> {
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

    /// 为宿主窗口签发令牌：同标签已有令牌时直接复用，窗口销毁时再按标签吊销。
    pub fn ensure_host_window_token(
        &self,
        window_label: &str,
        kind: WindowKind,
        workspace_id: Option<WorkspaceId>,
        subject_id: Option<String>,
    ) -> anyhow::Result<Token> {
        let mut windows = match self.host_windows.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(token) = windows.get(window_label) {
            return Ok(token.clone());
        }
        let identity =
            TokenIdentity::host_window(window_label.to_string(), kind, workspace_id, subject_id);
        let token = {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.issue(identity)?
        };
        windows.insert(window_label.to_string(), token.clone());
        Ok(token)
    }

    /// 按窗口标签查宿主窗口令牌；不存在返回 None。
    pub fn host_window_token(&self, window_label: &str) -> Option<Token> {
        let windows = match self.host_windows.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        windows.get(window_label).cloned()
    }

    /// 按窗口标签查宿主窗口令牌与身份；页面路由注入引导数据前用于校验域归属。
    pub fn host_window_identity(&self, window_label: &str) -> Option<(Token, Arc<TokenIdentity>)> {
        let token = self.host_window_token(window_label)?;
        let tokens = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let identity = tokens.lookup(&token)?;
        Some((token, identity))
    }

    /// 吊销宿主窗口令牌并清理该窗口名下的宿主连接记录；窗口销毁时调用。
    pub fn revoke_host_window(&self, window_label: &str) -> Option<Token> {
        let token = {
            let mut windows = match self.host_windows.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            windows.remove(window_label)
        };
        let token = token?;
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
        {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.revoke(&token);
        }
        Some(token)
    }

    /// 清理一条连接上的全部运行时记录：宿主登记、连接句柄、订阅、心跳、定时器与实例挂接。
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
            let mut instances = match self.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            instances.detach_connection(connection_id);
        }
    }

    /// 指定工作区是否仍有存活的宿主窗口令牌（工作区主窗或分屏预设窗）。
    pub(crate) fn has_live_workspace_windows(&self, workspace_id: &WorkspaceId) -> bool {
        let tokens: Vec<Token> = {
            let windows = match self.host_windows.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            windows.values().cloned().collect()
        };
        let table = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for token in tokens {
            let Some(identity) = table.lookup(&token) else {
                continue;
            };
            let is_workspace_window = matches!(
                identity.window_kind,
                Some(WindowKind::Workspace | WindowKind::Presets)
            );
            if is_workspace_window && identity.workspace_id.as_ref() == Some(workspace_id) {
                return true;
            }
        }
        false
    }

    /// 指定工作区是否还有运行中的插件实例（含 Dock 与 Solo）。
    pub(crate) fn has_running_instances(&self, workspace_id: &WorkspaceId) -> bool {
        let instances = match self.instances.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for instance in instances.all() {
            if &instance.workspace_id == workspace_id {
                return true;
            }
        }
        false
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
mod tests {
    use super::HeartbeatTracker;
    use super::JsonlLogger;
    use super::ServerState;
    use cogx_core::GlobalSettingsStore;
    use cogx_core::MountSourceRegistry;
    use cogx_core::RateLimiter;
    use cogx_core::Token;
    use cogx_core::TokenTable;
    use cogx_core::WorkspaceRegistry;
    use cogx_core::bus::EventBus;
    use cogx_core::contract::PageConnectionId;
    use cogx_core::contract::PluginMode;
    use cogx_core::contract::PluginName;
    use cogx_core::contract::WorkspaceId;
    use cogx_core::identity::InstanceTable;
    use cogx_core::identity::TokenIdentity;
    use cogx_core::identity::WindowKind;
    use std::collections::HashMap;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::RwLock;
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::AtomicU64;

    // 组装最小 ServerState，避免单测启动真实网络与运行时；预签发控制中心窗口令牌。
    fn create_state(log_root: PathBuf) -> anyhow::Result<ServerState> {
        let mut token_table = TokenTable::new();
        let control_token = token_table.issue(TokenIdentity::control("control".to_string()))?;
        let mut host_windows = HashMap::new();
        host_windows.insert("control".to_string(), control_token);
        let registry_path = log_root.join("workspaces.json");
        let settings_path = registry_path_parent(&log_root);
        let cache_root = log_root.join("cache");
        let mount_sources = Arc::new(MountSourceRegistry::load(log_root.join("sources")));
        Ok(ServerState {
            port: 51234,
            host_windows: Mutex::new(host_windows),
            tokens: Mutex::new(token_table),
            instances: Mutex::new(InstanceTable::new()),
            connections: Mutex::new(HashMap::new()),
            bus: Mutex::new(EventBus::new()),
            liveness: Mutex::new(HeartbeatTracker::new()),
            fault_sender: Mutex::new(None),
            plugin_assets: RwLock::new(HashMap::new()),
            workspace_registry: Mutex::new(WorkspaceRegistry::load(registry_path)),
            workspaces: RwLock::new(HashMap::new()),
            host_connections: Mutex::new(HashMap::new()),
            window_requests: Mutex::new(None),
            ready_timeout_secs: 0,
            host_root: PathBuf::new(),
            inject_script: String::new(),
            import_root: PathBuf::new(),
            upload_meta_lock: Mutex::new(()),
            logger: JsonlLogger::new(log_root),
            next_connection_id: AtomicU64::new(0),
            timers: None,
            settings: GlobalSettingsStore::load(settings_path),
            cache_root,
            startup_show_control: AtomicBool::new(true),
            data_cache: RwLock::new(HashMap::new()),
            rate_limiter: Mutex::new(RateLimiter::new()),
            notifications: Mutex::new(HashMap::new()),
            pending_confirms: Mutex::new(HashMap::new()),
            next_notification_id: AtomicU64::new(0),
            mount_sources,
            app_handle: None,
        })
    }

    // 测试环境用日志根目录拼出设置文件路径，避免写到真实用户目录。
    fn registry_path_parent(log_root: &std::path::Path) -> PathBuf {
        log_root.join("settings.json")
    }

    // 覆盖：页面连接编号从 1 开始单调递增。
    #[test]
    fn connection_ids_start_at_one_and_increase() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("state-ids")?;
        let state = create_state(root.clone())?;
        assert_eq!(state.next_connection_id(), PageConnectionId(1));
        assert_eq!(state.next_connection_id(), PageConnectionId(2));
        assert_eq!(state.next_connection_id(), PageConnectionId(3));
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：登记本地实例不写启动日志，同域重复登记被拒并回收临时令牌。
    #[test]
    fn register_local_instance_skips_logging_and_rejects_duplicate() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("state-register")?;
        let log_root = root.join("logs");
        let state = create_state(log_root.clone())?;
        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_name = PluginName::parse("alpha")?;

        let registered = state.register_local_instance(
            &workspace_id,
            &plugin_name,
            PluginMode::Dock,
            "workspace-w-00".to_string(),
        )?;
        assert_eq!(registered.domain, "alpha.local.w-00.localhost");
        assert!(registered.started_at > 0);
        // 同域重复登记被拒绝，且临时令牌被回收
        let duplicate = state.register_local_instance(
            &workspace_id,
            &plugin_name,
            PluginMode::Dock,
            "workspace-w-00".to_string(),
        );
        assert!(duplicate.is_err());
        // 控制中心窗口令牌 + 本次登记的插件令牌
        let token_count = match state.tokens.lock() {
            Ok(table) => table.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        };
        assert_eq!(token_count, 2);
        // token_ready 是纯内存动作，不写启动日志
        assert!(!log_root.join("startup").exists());

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：令牌代际/阶段不匹配时不终止；终止时清空运行时状态并最后吊销令牌。
    #[test]
    fn terminate_instance_cleans_runtime_state_and_revokes_token_last() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("state-terminate")?;
        let state = create_state(root.join("logs"))?;
        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_name = PluginName::parse("alpha")?;
        let registered = state.register_local_instance(
            &workspace_id,
            &plugin_name,
            PluginMode::Dock,
            "workspace-w-00".to_string(),
        )?;
        let domain = registered.domain.clone();
        let token = registered.token.clone();

        // 挂一条连接与订阅，模拟运行中的页面
        let connection = state.next_connection_id();
        let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
        {
            let mut connections = match state.connections.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            connections.insert(connection, super::ConnectionHandle { sender });
        }
        {
            let mut instances = match state.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            assert!(instances.add_connection(&domain, connection));
        }
        {
            let mut bus = match state.bus.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            bus.subscribe(
                connection,
                workspace_id.clone(),
                cogx_core::contract::PluginId::from_parts(
                    &cogx_core::contract::SourceId::local(),
                    &plugin_name,
                ),
                1,
                1,
                vec![cogx_core::contract::EventName::parse("ping")?],
            )?;
        }
        {
            let mut assets = match state.plugin_assets.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            assets.insert(
                domain.clone(),
                super::PluginAsset {
                    directory: root.join("plugin-dir"),
                    meta: cogx_core::plugin::meta::parse_index_meta(&plugin_name, b""),
                },
            );
        }

        // 令牌不匹配或非 loading 阶段都不能结束实例
        let other_token = Token::parse("ffffffffffffffffffffffffffffffff")?;
        assert!(
            state
                .terminate_instance(&domain, Some(&other_token), true, |_| {})
                .is_none()
        );
        {
            let mut instances = match state.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            instances.mark_ready(&domain)?;
        }
        assert!(
            state
                .terminate_instance(&domain, Some(&token), true, |_| {})
                .is_none()
        );

        let logged = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let logged_flag = std::sync::Arc::clone(&logged);
        let removed = state.terminate_instance(&domain, Some(&token), false, |instance| {
            assert_eq!(instance.domain(), domain);
            // 令牌最后清理：日志回调执行时令牌仍然有效
            let tokens = match state.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            assert!(tokens.lookup(&token).is_some());
            logged_flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        assert!(removed.is_some());
        assert!(logged.load(std::sync::atomic::Ordering::SeqCst));
        // 插件令牌被吊销，控制中心窗口令牌仍保留
        let token_count = match state.tokens.lock() {
            Ok(table) => table.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        };
        assert_eq!(token_count, 1);
        let instance_count = match state.instances.lock() {
            Ok(table) => table.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        };
        assert_eq!(instance_count, 0);
        let connection_count = match state.connections.lock() {
            Ok(table) => table.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        };
        assert_eq!(connection_count, 0);
        let subscription_count = match state.bus.lock() {
            Ok(bus) => bus.subscription_count(),
            Err(poisoned) => poisoned.into_inner().subscription_count(),
        };
        assert_eq!(subscription_count, 0);
        let asset_count = match state.plugin_assets.read() {
            Ok(assets) => assets.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        };
        assert_eq!(asset_count, 0);

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：宿主窗口令牌按标签幂等签发、可查身份与工作区存活状态，吊销后令牌失效。
    #[test]
    fn host_window_tokens_issue_revoke_and_track_workspace_windows() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("state-host-windows")?;
        let state = create_state(root.join("logs"))?;
        let workspace_id = WorkspaceId::parse("w-00")?;
        let first = state.ensure_host_window_token(
            "workspace-w-00",
            WindowKind::Workspace,
            Some(workspace_id.clone()),
            None,
        )?;
        let second = state.ensure_host_window_token(
            "workspace-w-00",
            WindowKind::Workspace,
            Some(workspace_id.clone()),
            None,
        )?;
        assert_eq!(first, second);
        assert!(state.has_live_workspace_windows(&workspace_id));
        let identity = state.host_window_identity("workspace-w-00");
        assert!(identity.is_some());
        if let Some((token, identity)) = identity {
            assert_eq!(token, first);
            assert_eq!(identity.window_kind, Some(WindowKind::Workspace));
            assert_eq!(identity.workspace_id, Some(workspace_id.clone()));
        }
        assert!(state.revoke_host_window("workspace-w-00").is_some());
        assert!(state.host_window_token("workspace-w-00").is_none());
        assert!(state.authenticate(first.as_str()).is_none());
        assert!(!state.has_live_workspace_windows(&workspace_id));
        // 控制中心令牌不受工作区窗口吊销影响
        assert!(state.host_window_token("control").is_some());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
