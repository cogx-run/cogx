use std::collections::HashMap;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use cogx_core::RunningInstance;
use cogx_core::Token;
use cogx_core::TokenTable;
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
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::InstanceTable;
use cogx_core::identity::TokenIdentity;
use cogx_core::liveness::HeartbeatTracker;
use cogx_core::plugin_domain;
use cogx_core::time::now_unix_ms;
use tokio::sync::mpsc::UnboundedSender;

use crate::log::JsonlLogger;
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
    /// 宿主页使用的固定令牌。
    pub(crate) host_token: Token,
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
    /// 当前已登记的宿主页面连接编号，用于广播宿主状态变化。
    pub(crate) host_connections: Mutex<HashSet<PageConnectionId>>,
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
        let source = SourceId::local();
        let domain = plugin_domain(plugin_name, &source, workspace_id);
        let identity =
            TokenIdentity::plugin(workspace_id.clone(), source.clone(), plugin_name.clone());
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
            source,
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
        Some(removed)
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

    /// 宿主令牌是否存在；宿主域页面注入引导数据时使用。
    pub fn host_token(&self) -> &Token {
        &self.host_token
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
    use cogx_core::Token;
    use cogx_core::TokenTable;
    use cogx_core::WorkspaceRegistry;
    use cogx_core::bus::EventBus;
    use cogx_core::contract::PageConnectionId;
    use cogx_core::contract::PluginMode;
    use cogx_core::contract::PluginName;
    use cogx_core::contract::WorkspaceId;
    use cogx_core::identity::InstanceTable;
    use std::collections::HashMap;
    use std::collections::HashSet;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::RwLock;
    use std::sync::atomic::AtomicU64;

    // 组装最小 ServerState，避免单测启动真实网络与运行时。
    fn create_state(log_root: PathBuf) -> anyhow::Result<ServerState> {
        let host_token = Token::parse("0123456789abcdef0123456789abcdef")?;
        let registry_path = log_root.join("workspaces.json");
        Ok(ServerState {
            port: 51234,
            host_token,
            tokens: Mutex::new(TokenTable::new()),
            instances: Mutex::new(InstanceTable::new()),
            connections: Mutex::new(HashMap::new()),
            bus: Mutex::new(EventBus::new()),
            liveness: Mutex::new(HeartbeatTracker::new()),
            fault_sender: Mutex::new(None),
            plugin_assets: RwLock::new(HashMap::new()),
            workspace_registry: Mutex::new(WorkspaceRegistry::load(registry_path)),
            workspaces: RwLock::new(HashMap::new()),
            host_connections: Mutex::new(HashSet::new()),
            window_requests: Mutex::new(None),
            ready_timeout_secs: 0,
            host_root: PathBuf::new(),
            inject_script: String::new(),
            import_root: PathBuf::new(),
            upload_meta_lock: Mutex::new(()),
            logger: JsonlLogger::new(log_root),
            next_connection_id: AtomicU64::new(0),
        })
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
        let token_count = match state.tokens.lock() {
            Ok(table) => table.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        };
        assert_eq!(token_count, 1);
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
        let token_count = match state.tokens.lock() {
            Ok(table) => table.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        };
        assert_eq!(token_count, 0);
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
}
