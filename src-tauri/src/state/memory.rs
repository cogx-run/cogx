//! 插件级内存估算：记录启动前后进程树内存基线，差值作为粗估并随实例生命周期清理。

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use super::ServerState;
use crate::metrics::memory_delta;
use crate::metrics::plugin_memory_supported;
use crate::metrics::process_tree_memory_bytes;

/// 等待启动前基线完成的轮询次数与间隔（仅后台估算线程内部等待）。
const BASELINE_WAIT_ATTEMPTS: usize = 20;
const BASELINE_WAIT_INTERVAL_MS: u64 = 100;

impl ServerState {
    /// 插件启动前异步抓取进程树内存基线；非 Windows 或抓取失败时保持为空。
    pub(crate) fn spawn_memory_baseline(self: &Arc<Self>, domain: &str) {
        if !plugin_memory_supported() {
            return;
        }
        let state = Arc::clone(self);
        let domain_owned = domain.to_string();
        std::thread::spawn(move || {
            let Some(bytes) = process_tree_memory_bytes() else {
                return;
            };
            if !state.instance_running(&domain_owned) {
                return;
            }
            let mut baselines = match state.memory_baselines.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            baselines.insert(domain_owned, bytes);
        });
    }

    /// 插件进入 ready 后异步抓取进程树内存，与启动前基线作差写入估算表。
    pub(crate) fn spawn_memory_estimate(self: &Arc<Self>, domain: &str) {
        if !plugin_memory_supported() {
            return;
        }
        let state = Arc::clone(self);
        let domain_owned = domain.to_string();
        std::thread::spawn(move || {
            let after = process_tree_memory_bytes();
            let before = state.wait_memory_baseline(&domain_owned);
            let Some(delta) = memory_delta(before, after) else {
                return;
            };
            if !state.instance_running(&domain_owned) {
                return;
            }
            let mut memory = match state.plugin_memory.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            memory.insert(domain_owned, delta);
        });
    }

    /// 清理实例的启动基线与内存估算；实例结束或重启时调用。
    pub(crate) fn clear_plugin_memory(&self, domain: &str) {
        {
            let mut baselines = match self.memory_baselines.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            baselines.remove(domain);
        }
        let mut memory = match self.plugin_memory.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        memory.remove(domain);
    }

    /// 查询单个运行实例的内存估算字节数；未测量或平台不支持返回 None。
    pub(crate) fn plugin_memory_bytes(&self, domain: &str) -> Option<u64> {
        let memory = match self.plugin_memory.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        memory.get(domain).copied()
    }

    /// 返回全部实例内存估算快照，供数据管理报告组装使用。
    pub(crate) fn plugin_memory_snapshot(&self) -> HashMap<String, u64> {
        let memory = match self.plugin_memory.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        memory.clone()
    }

    // 等待启动前基线写入；实例已结束或超时未抓到时返回 None。
    fn wait_memory_baseline(&self, domain: &str) -> Option<u64> {
        for _ in 0..BASELINE_WAIT_ATTEMPTS {
            {
                let mut baselines = match self.memory_baselines.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                if let Some(bytes) = baselines.remove(domain) {
                    return Some(bytes);
                }
            }
            if !self.instance_running(domain) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(BASELINE_WAIT_INTERVAL_MS));
        }
        None
    }

    // 检查插件域当前是否仍有运行实例。
    fn instance_running(&self, domain: &str) -> bool {
        let tokens = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.lookup_by_domain(domain).is_some()
    }
}
