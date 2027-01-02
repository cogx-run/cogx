//! 工作区运行时：持有添加到工作区清单、扫描结果、存储服务、回收站服务与导入互斥锁。

use std::collections::HashMap;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;

use crate::DockStore;
use crate::MountSourceRegistry;
use crate::PermissionService;
use crate::PluginStore;
use crate::PresetStore;
use crate::TrashService;
use crate::WorkspaceFiles;
use crate::contract::PluginEntry;
use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceRecord;
use crate::lock_recover;
use crate::plugin::ScannedPlugin;
use crate::plugin::scan_plugins;
use crate::plugin::scan_prefixed_plugins;
use crate::read_recover;
use crate::storage::StorageService;
use crate::workspace::COGX_DIR_NAME;
use crate::write_recover;

use super::tabs::WorkspaceTabsState;

/// 工作区插件目标：添加到工作区条目在前、未添加到工作区的已安装插件在后。
pub struct PluginTarget {
    /// 插件标识（含来源前缀）。
    pub plugin_id: PluginId,
    /// 添加到工作区清单里的条目；未添加到工作区的挂载/本地插件为空。
    pub entry: Option<PluginEntry>,
    /// 扫描到的插件代码信息；本机没有代码时为空。
    pub scanned: Option<ScannedPlugin>,
}

/// 一个已打开工作区的运行时状态：添加到工作区清单、扫描目录与各项服务。
///
/// 字段只在 Core 内部可见，外部（宿主适配层）统一通过访问器读取。
pub struct WorkspaceRuntime {
    /// 全局登记表里的工作区记录。
    pub(crate) record: WorkspaceRecord,
    /// 工作区根目录。
    pub(crate) root: PathBuf,
    /// `.cogx/plugins/` 扫描根。
    pub(crate) plugins_root: PathBuf,
    /// 随客户端打包的只读内置插件代码根目录。
    pub(crate) built_in_root: PathBuf,
    /// `plugins.json` 内存镜像。
    pub(crate) store: Mutex<PluginStore>,
    /// `presets.json` 内存镜像。
    pub(crate) preset_store: Mutex<PresetStore>,
    /// `dock.json` 内存镜像。
    pub(crate) dock_store: Mutex<DockStore>,
    /// 本地扫描结果，按插件标识索引。
    pub(crate) scanned: RwLock<HashMap<PluginId, ScannedPlugin>>,
    /// 该工作区的存储服务。
    pub(crate) storage: StorageService,
    /// 该工作区的回收站服务。
    pub(crate) trash: TrashService,
    /// 该工作区的授权文件服务：按需读写磁盘，不在工作区打开时常驻授权表。
    pub(crate) permissions: PermissionService,
    /// 该工作区的用户文件服务（按授权表判定访问范围）。
    pub(crate) files: WorkspaceFiles,
    /// 全局挂载源登记表：工作区原路径扫描挂载目录插件。
    pub(crate) mount_sources: Arc<MountSourceRegistry>,
    /// 工作区标签页内存状态：由 Rust 维护，不落盘。
    pub(crate) tabs: Mutex<WorkspaceTabsState>,
}

impl WorkspaceRuntime {
    /// 工作区登记记录。
    pub fn record(&self) -> &WorkspaceRecord {
        &self.record
    }

    /// 工作区根目录。
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// 工作区插件存储服务。
    pub fn storage(&self) -> &StorageService {
        &self.storage
    }

    /// 工作区回收站服务。
    pub fn trash(&self) -> &TrashService {
        &self.trash
    }

    /// 工作区授权文件服务。
    pub fn permissions(&self) -> &PermissionService {
        &self.permissions
    }

    /// 工作区用户文件服务。
    pub fn files(&self) -> &WorkspaceFiles {
        &self.files
    }

    /// 按插件标识查添加到工作区清单条目。
    pub fn entry(&self, plugin_id: &PluginId) -> Option<PluginEntry> {
        let store = lock_recover(&self.store);
        store.entry(plugin_id).cloned()
    }

    /// 恢复被旧版校对误标为未添加的挂载源记录；返回恢复条数。
    pub fn restore_downgraded_mount_added(&self) -> anyhow::Result<usize> {
        let mut store = lock_recover(&self.store);
        store.restore_downgraded_mount_added()
    }
}

impl WorkspaceRuntime {
    /// 加载工作区运行时：读取添加到工作区清单、扫描插件并初始化存储占用；授权按插件启动时按需读取。
    pub fn load(
        record: WorkspaceRecord,
        mount_sources: Arc<MountSourceRegistry>,
        built_in_root: PathBuf,
    ) -> anyhow::Result<Arc<Self>> {
        let root = PathBuf::from(&record.path);
        let cogx_dir = root.join(COGX_DIR_NAME);
        let plugins_root = cogx_dir.join("plugins");
        let store_path = cogx_dir.join("plugins.json");
        let preset_store_path = cogx_dir.join("presets.json");
        let dock_store_path = cogx_dir.join("dock.json");
        let permissions = PermissionService::new(&root);
        let storage = StorageService::new(cogx_dir.join("storage"));
        let files = WorkspaceFiles::new(&root);
        let runtime = Arc::new(Self {
            record,
            root: root.clone(),
            plugins_root,
            built_in_root,
            store: Mutex::new(PluginStore::load(store_path)),
            preset_store: Mutex::new(PresetStore::load(preset_store_path)),
            dock_store: Mutex::new(DockStore::load(dock_store_path)),
            scanned: RwLock::new(HashMap::new()),
            storage,
            trash: TrashService::load(&root),
            permissions,
            files,
            mount_sources,
            tabs: Mutex::new(WorkspaceTabsState::default()),
        });
        runtime.rescan()?;
        for plugin_id in runtime.scanned_plugin_ids() {
            runtime.storage.initialize_usage(&plugin_id)?;
        }
        Ok(runtime)
    }

    /// 重新扫描本地插件目录与全部挂载源目录；挂载源不可用时跳过该来源。
    pub fn rescan(&self) -> anyhow::Result<()> {
        let mut next: HashMap<PluginId, ScannedPlugin> = HashMap::new();
        let plugins = scan_plugins(&self.plugins_root)?;
        for plugin in plugins {
            let plugin_id = PluginId::from_parts(&SourceId::local(), &plugin.plugin_name);
            next.insert(plugin_id, plugin);
        }
        for (source_id, directory) in self.mount_sources.scan_entries() {
            let mounted = match scan_plugins(&directory) {
                Ok(value) => value,
                Err(_) => continue,
            };
            for plugin in mounted {
                let plugin_id = PluginId::from_parts(&source_id, &plugin.plugin_name);
                next.entry(plugin_id).or_insert(plugin);
            }
        }
        for (source_id, directory) in self.mount_sources.github_install_roots() {
            let installed = match scan_plugins(&directory) {
                Ok(value) => value,
                Err(_) => continue,
            };
            for plugin in installed {
                let plugin_id = PluginId::from_parts(&source_id, &plugin.plugin_name);
                next.entry(plugin_id).or_insert(plugin);
            }
        }
        // 内置插件根目录随客户端打包，只读且目录名必须携带 built-in 来源前缀。
        if !self.built_in_root.as_os_str().is_empty()
            && let Ok(built_in_plugins) =
                scan_prefixed_plugins(&self.built_in_root, Some(&SourceId::built_in()))
        {
            for plugin in built_in_plugins {
                let source = plugin.source.clone().unwrap_or_else(SourceId::built_in);
                let plugin_id = PluginId::from_parts(&source, &plugin.plugin_name);
                next.entry(plugin_id).or_insert(plugin);
            }
        }
        let mut scanned = write_recover(&self.scanned);
        *scanned = next;
        Ok(())
    }

    /// 按固定顺序收集插件目标：添加到工作区条目保持清单顺序，其余已安装插件按插件名排序。
    ///
    /// 插件列表与数据管理共用同一份排序/去重规则，避免两处结果漂移。
    pub fn ordered_targets(&self) -> Vec<PluginTarget> {
        let entries = self.entries_snapshot();
        let scanned = self.scanned_snapshot();
        let mut all_entries: HashMap<PluginId, PluginEntry> = HashMap::new();
        for entry in &entries {
            all_entries.insert(entry.plugin_id(), entry.clone());
        }
        let mut targets: Vec<PluginTarget> = Vec::new();
        let mut seen: HashSet<PluginId> = HashSet::new();
        for entry in &entries {
            if !entry.added {
                continue;
            }
            let plugin_id = entry.plugin_id();
            if !seen.insert(plugin_id.clone()) {
                continue;
            }
            let scanned_plugin = scanned.get(&plugin_id).cloned();
            targets.push(PluginTarget {
                plugin_id,
                entry: Some(entry.clone()),
                scanned: scanned_plugin,
            });
        }
        let mut extras: Vec<(PluginId, ScannedPlugin)> = Vec::new();
        for (plugin_id, plugin) in &scanned {
            if !seen.contains(plugin_id) {
                extras.push((plugin_id.clone(), plugin.clone()));
            }
        }
        extras.sort_by(|left, right| {
            left.1
                .plugin_name
                .cmp(&right.1.plugin_name)
                .then_with(|| left.0.cmp(&right.0))
        });
        for (plugin_id, plugin) in extras {
            let entry = all_entries.get(&plugin_id).cloned();
            targets.push(PluginTarget {
                plugin_id,
                entry,
                scanned: Some(plugin),
            });
        }
        targets
    }

    /// 取插件导航栏的用户覆盖值；没有条目或未设置时为空。
    pub fn entry_navbar(&self, plugin_id: &PluginId) -> Option<bool> {
        let store = lock_recover(&self.store);
        store.entry(plugin_id).and_then(|entry| entry.navbar)
    }

    /// 判断已添加到工作区插件是否开启了代码变化自动重载。
    pub fn entry_auto_reload(&self, plugin_id: &PluginId) -> bool {
        let store = lock_recover(&self.store);
        match store.entry(plugin_id) {
            Some(entry) => entry.auto_reload,
            None => false,
        }
    }

    /// 取指定插件标识对应的扫描结果快照。
    pub fn scanned_plugin(&self, plugin_id: &PluginId) -> Option<ScannedPlugin> {
        let scanned = read_recover(&self.scanned);
        scanned.get(plugin_id).cloned()
    }

    /// 列出当前扫描到的全部插件标识（读锁内复制一份键列表）。
    pub fn scanned_plugin_ids(&self) -> Vec<PluginId> {
        let scanned = read_recover(&self.scanned);
        scanned.keys().cloned().collect()
    }

    /// 复制一份扫描结果，供组装列表时脱离读锁使用。
    pub fn scanned_snapshot(&self) -> HashMap<PluginId, ScannedPlugin> {
        let scanned = read_recover(&self.scanned);
        scanned.clone()
    }

    /// 复制一份添加到工作区条目，避免在令牌表加锁期间持有清单锁。
    pub fn entries_snapshot(&self) -> Vec<PluginEntry> {
        let store = lock_recover(&self.store);
        store.entries().to_vec()
    }

    /// 预设清单加载警告文本。
    pub fn preset_load_warning(&self) -> Option<String> {
        let store = lock_recover(&self.preset_store);
        store.load_warning().map(|value| value.to_string())
    }

    /// 程序坞配置加载警告文本。
    pub fn dock_load_warning(&self) -> Option<String> {
        let store = lock_recover(&self.dock_store);
        store.load_warning().map(|value| value.to_string())
    }

    /// 批量登记添加到工作区条目；遇到第一个错误立即返回，已成功的条目保留。
    pub fn add_to_workspaces(&self, items: &[(SourceId, PluginName)]) -> anyhow::Result<()> {
        let mut store = lock_recover(&self.store);
        for (source, plugin_name) in items {
            store.add_to_workspace(source.clone(), plugin_name.clone())?;
        }
        Ok(())
    }
}
