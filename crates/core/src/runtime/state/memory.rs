//! 插件级内存估算：记录启动前后进程树内存基线，差值作为粗估并随实例生命周期清理。
//!
//! 进程树内存采集在独立线程执行，采集结果通过 Core 队列回写，状态仍只由 Core 线程修改。

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use super::CoreRuntime;

/// 等待启动前基线完成的轮询次数与间隔（仅后台估算线程内部等待）。
const BASELINE_WAIT_ATTEMPTS: usize = 20;
const BASELINE_WAIT_INTERVAL_MS: u64 = 100;

impl CoreRuntime {
    /// 插件启动前异步抓取进程树内存基线；非 Windows 或抓取失败时保持为空。
    pub fn spawn_memory_baseline(&self, domain: &str) {
        if !self.metrics_port.plugin_memory_supported() {
            return;
        }
        let Some(handle) = self.self_handle() else {
            return;
        };
        let Some(launch_id) = self.instance_launch_id(domain) else {
            return;
        };
        let metrics_port = Arc::clone(&self.metrics_port);
        let domain_owned = domain.to_string();
        std::thread::spawn(move || {
            let Some(bytes) = metrics_port.process_tree_memory_bytes() else {
                return;
            };
            let _ = handle.call_blocking(move |core| {
                if core.instance_launch_id(&domain_owned) != Some(launch_id) {
                    return;
                }
                let mut baselines = core.plugin_resources.memory_baselines();
                baselines.insert(domain_owned, bytes);
            });
        });
    }

    /// 插件进入 ready 后异步抓取进程树内存，与启动前基线作差写入估算表。
    pub fn spawn_memory_estimate(&self, domain: &str) {
        if !self.metrics_port.plugin_memory_supported() {
            return;
        }
        let Some(handle) = self.self_handle() else {
            return;
        };
        let Some(launch_id) = self.instance_launch_id(domain) else {
            return;
        };
        let metrics_port = Arc::clone(&self.metrics_port);
        let domain_owned = domain.to_string();
        std::thread::spawn(move || {
            let Some(after) = metrics_port.process_tree_memory_bytes() else {
                return;
            };
            let Some(before) = wait_memory_baseline(&handle, &domain_owned, launch_id) else {
                return;
            };
            if after <= before {
                return;
            }
            let delta = after - before;
            let _ = handle.call_blocking(move |core| {
                if core.instance_launch_id(&domain_owned) != Some(launch_id) {
                    return;
                }
                let mut memory = core.plugin_resources.plugin_memory();
                memory.insert(domain_owned, delta);
            });
        });
    }

    /// 清理实例的启动基线与内存估算；实例结束或重启时调用。
    pub fn clear_plugin_memory(&self, domain: &str) {
        {
            let mut baselines = self.plugin_resources.memory_baselines();
            baselines.remove(domain);
        }
        let mut memory = self.plugin_resources.plugin_memory();
        memory.remove(domain);
    }

    /// 查询单个运行实例的内存估算字节数；未测量或平台不支持返回 None。
    pub fn plugin_memory_bytes(&self, domain: &str) -> Option<u64> {
        let memory = self.plugin_resources.plugin_memory();
        memory.get(domain).copied()
    }

    /// 返回全部实例内存估算快照，供数据管理报告组装使用。
    pub fn plugin_memory_snapshot(&self) -> HashMap<String, u64> {
        let memory = self.plugin_resources.plugin_memory();
        memory.clone()
    }

    /// 读取插件域当前运行实例的启动代际；无实例时返回 None。
    ///
    /// 后台采集线程回写内存估算前据此校验版本，避免旧代际结果写进重启后的新实例。
    pub fn instance_launch_id(&self, domain: &str) -> Option<u64> {
        self.with_tokens(|tokens| {
            tokens
                .lookup_by_domain(domain)
                .and_then(|entry| entry.launch_id())
        })
    }
}

// 后台线程轮询 Core 线程取启动前基线；实例已结束、代际变化或超时未抓到时返回 None。
fn wait_memory_baseline(
    handle: &crate::runtime::actor::CoreHandle,
    domain: &str,
    launch_id: u64,
) -> Option<u64> {
    for _ in 0..BASELINE_WAIT_ATTEMPTS {
        let domain_owned = domain.to_string();
        let (baseline, same_launch) = handle
            .call_blocking(move |core| {
                if core.instance_launch_id(&domain_owned) != Some(launch_id) {
                    return (None, false);
                }
                let mut baselines = core.plugin_resources.memory_baselines();
                if let Some(bytes) = baselines.remove(&domain_owned) {
                    return (Some(bytes), true);
                }
                (None, true)
            })
            .ok()?;
        if let Some(bytes) = baseline {
            return Some(bytes);
        }
        if !same_launch {
            return None;
        }
        std::thread::sleep(Duration::from_millis(BASELINE_WAIT_INTERVAL_MS));
    }
    None
}
