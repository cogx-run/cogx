use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::sync::RwLock;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use cogx_core::bus::EventBus;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginName;
use cogx_core::contract::SourceId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::InstanceTable;
use cogx_core::identity::TokenIdentity;
use cogx_core::plugin_domain;
use cogx_core::RunningInstance;
use cogx_core::Token;
use cogx_core::TokenTable;
use tokio::sync::mpsc::UnboundedSender;

use crate::log::JsonlLogger;

/// 一条页面连接的发送句柄：WS 任务从通道读出序列化后的帧并发送。
#[derive(Debug, Clone)]
pub struct ConnectionHandle {
    pub id: PageConnectionId,
    pub sender: UnboundedSender<String>,
}

/// 本地登记实例的返回信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredInstance {
    pub domain: String,
    pub started_at: i64,
}

/// 宿主共享状态：实例表、令牌表、页面连接表、订阅表与日志。
pub struct ServerState {
    pub(crate) port: u16,
    pub(crate) host_token: Token,
    pub(crate) tokens: Mutex<TokenTable>,
    pub(crate) instances: Mutex<InstanceTable>,
    pub(crate) connections: Mutex<HashMap<PageConnectionId, ConnectionHandle>>,
    pub(crate) bus: Mutex<EventBus>,
    pub(crate) plugin_dirs: RwLock<HashMap<String, PathBuf>>,
    pub(crate) host_root: PathBuf,
    pub(crate) inject_script: String,
    pub(crate) logger: JsonlLogger,
    pub(crate) next_connection_id: AtomicU64,
}

impl ServerState {
    /// 生成下一个页面连接编号，从 1 开始单调递增。
    pub fn next_connection_id(&self) -> PageConnectionId {
        let value = self.next_connection_id.fetch_add(1, Ordering::SeqCst);
        PageConnectionId(value + 1)
    }

    /// 登记本地插件实例：令牌进表、实例表按域占位，并记录 `token_ready`。
    pub fn register_local_instance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_name: &PluginName,
        mode: PluginMode,
        window_label: String,
    ) -> anyhow::Result<RegisteredInstance> {
        let source = SourceId::local();
        let plugin_id = PluginId::from_parts(&source, plugin_name);
        let domain = plugin_domain(plugin_name, &source, workspace_id);
        let identity = TokenIdentity {
            domain: domain.clone(),
            workspace_id: Some(workspace_id.clone()),
            plugin_id: Some(plugin_id.clone()),
            source: Some(source.clone()),
            plugin_name: Some(plugin_name.clone()),
            mode: Some(mode),
            window_label: Some(window_label.clone()),
        };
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
        self.logger
            .log_startup("info", workspace_id, &plugin_id, "token_ready", 0, None);
        Ok(RegisteredInstance {
            domain,
            started_at,
        })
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
        table.lookup(&token).cloned()
    }

    /// 宿主令牌是否存在；宿主域页面注入引导数据时使用。
    pub fn host_token(&self) -> &Token {
        &self.host_token
    }

    /// 向指定页面连接投递一条已序列化的帧。
    pub fn send_text(&self, connection: PageConnectionId, text: String) -> bool {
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
        sender.send(text).is_ok()
    }
}

/// 当前 Unix 毫秒时间戳。
pub fn now_unix_ms() -> i64 {
    // 时间早于 Unix 纪元或超出 i64 范围时做饱和处理，不影响业务。
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_millis()).unwrap_or(i64::MAX),
        Err(_) => 0,
    }
}

/// 从启动时间算到当前经过的毫秒数。
pub fn elapsed_ms_since(started_at: i64) -> u64 {
    let now = now_unix_ms();
    if now <= started_at {
        return 0;
    }
    u64::try_from(now - started_at).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::elapsed_ms_since;
    use super::now_unix_ms;
    use super::JsonlLogger;
    use super::ServerState;
    use cogx_core::bus::EventBus;
    use cogx_core::contract::PageConnectionId;
    use cogx_core::contract::PluginMode;
    use cogx_core::contract::PluginName;
    use cogx_core::contract::WorkspaceId;
    use cogx_core::identity::InstanceTable;
    use cogx_core::Token;
    use cogx_core::TokenTable;
    use std::collections::HashMap;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;
    use std::sync::Mutex;
    use std::sync::RwLock;
    use std::time::SystemTime;
    use std::time::UNIX_EPOCH;

    fn create_temp_root(tag: &str) -> anyhow::Result<PathBuf> {
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_nanos(),
            Err(_) => 0,
        };
        let root = std::env::temp_dir().join(format!(
            "cogx-state-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root)?;
        Ok(root)
    }

    fn create_state(log_root: PathBuf) -> anyhow::Result<ServerState> {
        let host_token = Token::parse("0123456789abcdef0123456789abcdef")?;
        Ok(ServerState {
            port: 51234,
            host_token,
            tokens: Mutex::new(TokenTable::new()),
            instances: Mutex::new(InstanceTable::new()),
            connections: Mutex::new(HashMap::new()),
            bus: Mutex::new(EventBus::new()),
            plugin_dirs: RwLock::new(HashMap::new()),
            host_root: PathBuf::new(),
            inject_script: String::new(),
            logger: JsonlLogger::new(log_root),
            next_connection_id: AtomicU64::new(0),
        })
    }

    #[test]
    fn connection_ids_start_at_one_and_increase() -> anyhow::Result<()> {
        let root = create_temp_root("ids")?;
        let state = create_state(root.clone())?;
        assert_eq!(state.next_connection_id(), PageConnectionId(1));
        assert_eq!(state.next_connection_id(), PageConnectionId(2));
        assert_eq!(state.next_connection_id(), PageConnectionId(3));
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn elapsed_since_handles_future_and_past_boundaries() {
        let now = now_unix_ms();
        assert!(now > 0);
        assert_eq!(elapsed_ms_since(now + 10_000), 0);
        assert_eq!(elapsed_ms_since(i64::MAX), 0);
        assert!(elapsed_ms_since(now - 5_000) >= 5_000);
    }

    #[test]
    fn register_local_instance_logs_and_rejects_duplicate() -> anyhow::Result<()> {
        let root = create_temp_root("register")?;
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

        let directory = log_root.join("startup");
        let mut found_ready = false;
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let text = fs::read_to_string(entry.path())?;
            for line in text.lines() {
                let record: serde_json::Value = serde_json::from_str(line)?;
                if record["phase"] == "token_ready" {
                    found_ready = true;
                }
            }
        }
        assert!(found_ready);

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
