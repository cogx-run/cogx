//! 插件运行资源服务：统一持有插件域静态资源、进程树内存基线与内存估算结果。

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::RwLock;
use std::sync::RwLockReadGuard;
use std::sync::RwLockWriteGuard;

use super::CoreRuntime;
use super::PluginAsset;

impl CoreRuntime {
    /// 取插件域对应的静态资源目录与元数据快照；未登记返回 None。
    pub fn plugin_asset(&self, domain: &str) -> Option<PluginAsset> {
        let assets = self.plugin_resources.assets();
        assets.get(domain).cloned()
    }
}

/// 插件运行资源服务：按插件域索引静态资源目录与内存统计。
#[derive(Default)]
pub struct PluginResourceService {
    /// 插件域到目录与元数据的统一映射；只在实例运行期间存在。
    assets: RwLock<HashMap<String, PluginAsset>>,
    /// 插件启动前的进程树内存基线（字节）；键为插件域。
    memory_baselines: Mutex<HashMap<String, u64>>,
    /// 插件级内存估算结果（字节）；键为插件域。
    plugin_memory: Mutex<HashMap<String, u64>>,
}

impl PluginResourceService {
    /// 获取插件静态资源映射的读守卫。
    pub fn assets(&self) -> RwLockReadGuard<'_, HashMap<String, PluginAsset>> {
        self.assets
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 获取插件静态资源映射的写守卫。
    pub fn assets_mut(&self) -> RwLockWriteGuard<'_, HashMap<String, PluginAsset>> {
        self.assets
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 获取内存基线表的锁守卫。
    pub fn memory_baselines(&self) -> MutexGuard<'_, HashMap<String, u64>> {
        self.memory_baselines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 获取插件内存估算表的锁守卫。
    pub fn plugin_memory(&self) -> MutexGuard<'_, HashMap<String, u64>> {
        self.plugin_memory
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
