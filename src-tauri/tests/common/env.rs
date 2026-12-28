use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use anyhow::Context;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceRecord;
use cogx_core::file::write_atomic;
use cogx_tauri::server;
use cogx_tauri::server::ServerConfig;
use cogx_tauri::server::ServerHandle;
use cogx_tauri::window::WindowRequest;
use serde_json::Value;
use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::unbounded_channel;

use super::http::extract_bootstrap;
use super::http::http_request;

pub struct TempEnv {
    pub root: PathBuf,
    pub workspace: PathBuf,
    pub plugins: PathBuf,
    pub built_in: PathBuf,
    pub built_in_plugins: PathBuf,
    pub host: PathBuf,
    pub inject: PathBuf,
    pub ipc_inject: PathBuf,
    pub logs: PathBuf,
    pub registry: PathBuf,
    pub state_sync_interval_ms: u64,
    pub state_sync_timeout_ms: u64,
    startup_open: AtomicBool,
}

impl TempEnv {
    pub fn create(tag: &str) -> anyhow::Result<Self> {
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(value) => value.as_nanos(),
            Err(_) => 0,
        };
        let root = std::env::temp_dir().join(format!(
            "cogx-server-test-{tag}-{}-{nanos}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        let plugins = workspace.join(".cogx").join("plugins");
        let built_in = root.join("assets");
        let built_in_plugins = built_in.join("plugins");
        let host = root.join("host");
        let logs = root.join("logs");
        let inject = root.join("inject.js");
        let ipc_inject = root.join("inject-ipc.js");
        let registry = root.join("global").join("workspaces.json");
        fs::create_dir_all(&plugins)?;
        fs::create_dir_all(&built_in)?;
        fs::create_dir_all(&built_in_plugins)?;
        fs::create_dir_all(&host)?;
        fs::write(
            &inject,
            "window.__cogxInjected = true; // fake inject script",
        )?;
        fs::write(
            &ipc_inject,
            "window.__cogxIpcInjected = true; // fake ipc inject script",
        )?;
        let built_in_system = built_in.join("system");
        fs::create_dir_all(&built_in_system)?;
        fs::write(
            built_in_system.join("cogx-base.css"),
            ":root{--background:#ffffff;color-scheme:light}",
        )?;
        fs::write(
            host.join("index.html"),
            "<!DOCTYPE html><html><head><title>host</title></head><body>host</body></html>",
        )?;
        fs::write(
            host.join("workspace.html"),
            "<!DOCTYPE html><html><head><title>workspace</title></head><body>workspace</body></html>",
        )?;
        fs::write(
            host.join("presets.html"),
            "<!DOCTYPE html><html><head><title>presets</title></head><body>presets</body></html>",
        )?;
        fs::write(
            host.join("dock.html"),
            "<!DOCTYPE html><html><head><title>dock</title></head><body>dock</body></html>",
        )?;
        fs::write(
            host.join("dialog.html"),
            "<!DOCTYPE html><html><head><title>dialog</title></head><body>dialog</body></html>",
        )?;
        let canonical_workspace = fs::canonicalize(&workspace)?;
        let records = vec![WorkspaceRecord {
            workspace_id: WorkspaceId::parse("w-00")?,
            name: "test".to_string(),
            path: canonical_workspace.to_string_lossy().to_string(),
            last_opened_at: None,
            open_on_startup: true,
        }];
        write_atomic(&registry, &serde_json::to_vec_pretty(&records)?)?;
        Ok(Self {
            root,
            workspace,
            plugins,
            built_in,
            built_in_plugins,
            host,
            inject,
            ipc_inject,
            logs,
            registry,
            state_sync_interval_ms: 0,
            state_sync_timeout_ms: 0,
            startup_open: AtomicBool::new(true),
        })
    }

    pub fn with_state_sync(mut self, interval_ms: u64, timeout_ms: u64) -> Self {
        self.state_sync_interval_ms = interval_ms;
        self.state_sync_timeout_ms = timeout_ms;
        self
    }

    /// 把工作区登记项改为不随启动打开，用于验证按需 workspace.open。
    pub fn set_open_on_startup(&self, open_on_startup: bool) -> anyhow::Result<()> {
        self.set_startup_record(open_on_startup, None)
    }

    /// 写入单条工作区登记记录，可指定最后打开时间，用于验证启动偏好。
    pub fn set_startup_record(
        &self,
        open_on_startup: bool,
        last_opened_at: Option<i64>,
    ) -> anyhow::Result<()> {
        let canonical_workspace = fs::canonicalize(&self.workspace)?;
        let records = vec![WorkspaceRecord {
            workspace_id: WorkspaceId::parse("w-00")?,
            name: "test".to_string(),
            path: canonical_workspace.to_string_lossy().to_string(),
            last_opened_at,
            open_on_startup,
        }];
        self.startup_open.store(open_on_startup, Ordering::SeqCst);
        write_atomic(&self.registry, &serde_json::to_vec_pretty(&records)?)?;
        Ok(())
    }

    /// 全局设置文件路径：`<temp>/global/settings.json`。
    pub fn settings_path(&self) -> PathBuf {
        self.root.join("global").join("settings.json")
    }

    /// 写入全局设置文件，用于验证启动模式与批量拉起偏好。
    pub fn write_settings(&self, settings: &Value) -> anyhow::Result<()> {
        write_atomic(&self.settings_path(), &serde_json::to_vec_pretty(settings)?)?;
        Ok(())
    }

    pub fn add_plugin(&self, name: &str, index_html: &str) -> anyhow::Result<PathBuf> {
        let directory = self.plugins.join(name);
        fs::create_dir_all(&directory)?;
        fs::write(directory.join("index.html"), index_html)?;
        self.append_plugin_entry(name, true)?;
        Ok(directory)
    }

    /// 只写插件源码目录与 index.html，不写入 plugins.json 添加到工作区条目。
    pub fn write_plugin_source(&self, name: &str, index_html: &str) -> anyhow::Result<PathBuf> {
        let directory = self.plugins.join(name);
        fs::create_dir_all(&directory)?;
        fs::write(directory.join("index.html"), index_html)?;
        Ok(directory)
    }

    /// 写入内置插件源码目录与 index.html，不写入工作区 plugins.json。
    pub fn add_built_in_plugin(&self, name: &str, index_html: &str) -> anyhow::Result<PathBuf> {
        let directory = self.built_in_plugins.join(format!("built-in.{name}"));
        fs::create_dir_all(&directory)?;
        fs::write(directory.join("index.html"), index_html)?;
        Ok(directory)
    }

    // 向 .cogx/plugins.json 追加或更新测试插件条目。
    fn append_plugin_entry(&self, name: &str, enabled: bool) -> anyhow::Result<()> {
        let path = self.workspace.join(".cogx").join("plugins.json");
        let mut entries: Vec<Value> = match fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        let mut replaced = false;
        for entry in &mut entries {
            if entry.get("plugin_name").and_then(Value::as_str) == Some(name) {
                entry["enabled"] = json!(enabled);
                replaced = true;
            }
        }
        if !replaced {
            entries.push(json!({
                "source": "local",
                "plugin_name": name,
                "enabled": enabled,
            }));
        }
        let mut bytes = serde_json::to_vec_pretty(&entries)?;
        bytes.push(b'\n');
        write_atomic(&path, &bytes)?;
        Ok(())
    }

    /// 导入上传缓存根目录：测试环境落在临时全局目录下。
    pub fn import_root(&self) -> PathBuf {
        self.root.join("global").join("cache").join("import")
    }

    /// 全局缓存根目录。
    pub fn cache_root(&self) -> PathBuf {
        self.root.join("global").join("cache")
    }

    pub fn build_config(&self, timeout_secs: u64) -> ServerConfig {
        ServerConfig {
            host_root: self.host.clone(),
            base_style_path: self.built_in.join("system").join("cogx-base.css"),
            built_in_root: self.built_in_plugins.clone(),
            inject_script_path: self.inject.clone(),
            ipc_inject_script_path: self.ipc_inject.clone(),
            log_root: self.logs.clone(),
            workspace_registry_path: self.registry.clone(),
            import_cache_root: self.import_root(),
            cache_root: self.root.join("global").join("cache"),
            settings_path: self.root.join("global").join("settings.json"),
            default_language: cogx_core::contract::UiLanguage::ZhCn,
            sources_root: self.root.join("global").join("sources"),
            docs_root: self.built_in.join("doc"),
            ready_timeout_secs: timeout_secs,
            state_sync_interval_ms: self.state_sync_interval_ms,
            state_sync_timeout_ms: self.state_sync_timeout_ms,
            window_requests: None,
            app_handle: None,
        }
    }

    pub async fn start(&self) -> anyhow::Result<ServerHandle> {
        self.start_with_timeout(server::READY_TIMEOUT_SECS).await
    }

    pub async fn start_with_timeout(&self, timeout_secs: u64) -> anyhow::Result<ServerHandle> {
        let config = self.build_config(timeout_secs);
        let handle = server::start(config).await?;
        // 测试环境替代已删除的“随工作区自启”：工作区随启动打开时自动打开全部已登记插件。
        if self.startup_open.load(Ordering::SeqCst) {
            self.open_registered_plugins(&handle).await?;
        }
        Ok(handle)
    }

    // 读取测试工作区 plugins.json 并逐个打开已启用插件，保持旧测试依赖的启动后实例存在。
    async fn open_registered_plugins(&self, handle: &ServerHandle) -> anyhow::Result<()> {
        let path = self.workspace.join(".cogx").join("plugins.json");
        let raw = match fs::read_to_string(&path) {
            Ok(value) => value,
            Err(_) => return Ok(()),
        };
        let entries: Vec<Value> = serde_json::from_str(&raw).unwrap_or_default();
        for entry in entries {
            let enabled = entry
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let source = entry
                .get("source")
                .and_then(Value::as_str)
                .unwrap_or("local");
            let name = match entry.get("plugin_name").and_then(Value::as_str) {
                Some(value) if !value.is_empty() => value,
                _ => continue,
            };
            if !enabled || source != "local" {
                continue;
            }
            let plugin_id = cogx_core::contract::PluginId::parse(&format!("local.{name}"))?;
            let workspace_id = WorkspaceId::parse("w-00")?;
            let result = handle
                .state
                .core
                .call(move |core| {
                    let options = cogx_core::runtime::workspace::WakeOptions {
                        notify_failure: false,
                        ..Default::default()
                    };
                    core.open_plugin_internal(&workspace_id, &plugin_id, options)
                })
                .await?;
            if let Err(_error) = result {
                // 保留项目录等非法测试插件打开失败时忽略，由用例自行验证拒绝逻辑。
            }
        }
        Ok(())
    }

    /// 带窗口请求通道启动，返回服务句柄与窗口请求接收端。
    pub async fn start_with_windows(
        &self,
        timeout_secs: u64,
    ) -> anyhow::Result<(ServerHandle, UnboundedReceiver<WindowRequest>)> {
        let (sender, receiver) = unbounded_channel();
        let mut config = self.build_config(timeout_secs);
        config.window_requests = Some(sender);
        let handle = server::start(config).await?;
        if self.startup_open.load(Ordering::SeqCst) {
            self.open_registered_plugins(&handle).await?;
        }
        Ok((handle, receiver))
    }

    /// 读取宿主页引导数据里的宿主令牌。
    pub async fn host_token(&self, port: u16) -> anyhow::Result<String> {
        let host = format!("cogx.localhost:{port}");
        let page = http_request(port, "GET", Some(&host), "/index.html", &[]).await?;
        let bootstrap = extract_bootstrap(&page.body_text()?)?;
        bootstrap["token"]
            .as_str()
            .map(|value| value.to_string())
            .context("host token missing")
    }
}

impl Drop for TempEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
