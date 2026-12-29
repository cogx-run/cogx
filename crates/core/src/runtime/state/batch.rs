//! 插件批量操作：批量启动、批量关闭与批量重启都按令牌表逐项调用统一生命周期函数。
//!
//! 批量启动不做 ready 等待与超时队列：按顺序为每一项创建令牌、登记静态资源并触发承载页面或窗口，
//! 页面加载与握手交给 WebView 与插件注入脚本处理。

use crate::contract::PluginId;
use crate::contract::PresetId;
use crate::contract::WorkspaceId;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;

/// 插件启动位置：默认按配置，或分屏预设的普通槽 / Solo 槽。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WakePlacement {
    /// 按插件配置与令牌表决定的默认位置。
    Default,
    /// 分屏预设的普通槽（Dock 形态，承载预设当前窗口）。
    PresetPanel { preset_id: PresetId },
    /// 分屏预设的 Solo 槽（独立窗口）。
    PresetSolo { preset_id: PresetId },
}

/// 批量操作里的一项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchItem {
    /// 待启动插件。
    pub plugin_id: PluginId,
    /// 启动位置。
    pub placement: WakePlacement,
}

/// 批量关闭范围：工作区全部、指定窗口或指定分屏预设。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginStopScope {
    /// 工作区内全部插件实例（所有形态）。
    Workspace,
    /// 只终止指定窗口标签承载的插件实例（工作区主窗关闭时使用）。
    Window { window_label: String },
    /// 只终止归属指定分屏预设的插件实例。
    Preset { preset_id: PresetId },
}

impl CoreRuntime {
    /// 批量启动：按顺序为每一项创建令牌并唤醒；已运行或无法启动的项跳过并记日志。
    pub fn start_plugins_batch(&self, workspace_id: &WorkspaceId, items: Vec<BatchItem>) {
        for item in items {
            let already_running = {
                let tokens = lock_recover(&self.tokens);
                tokens.find_plugin(workspace_id, &item.plugin_id).is_some()
            };
            if already_running {
                continue;
            }
            let options =
                match self.wake_options_for_placement(workspace_id, &item.placement, false) {
                    Ok(value) => value,
                    Err(error) => {
                        self.log_batch_skip(
                            workspace_id,
                            &item.plugin_id,
                            "SKIPPED",
                            &error.to_string(),
                        );
                        continue;
                    }
                };
            if let Err(error) = self.open_plugin_internal(workspace_id, &item.plugin_id, options) {
                self.log_batch_skip(workspace_id, &item.plugin_id, "FAILED", &error.to_string());
            }
        }
    }

    /// 批量关闭：按范围终止插件实例，关闭其独立窗口并移除工作区标签；返回终止数量。
    pub fn stop_plugins(&self, workspace_id: &WorkspaceId, scope: &PluginStopScope) -> usize {
        let targets: Vec<PluginId> = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .plugin_instances()
                .into_iter()
                .filter(|entry| entry.workspace_id() == Some(workspace_id))
                .filter(|entry| match scope {
                    PluginStopScope::Workspace => true,
                    PluginStopScope::Window { window_label } => {
                        entry.window_label() == Some(window_label.as_str())
                    }
                    PluginStopScope::Preset { preset_id } => entry.preset_id() == Some(preset_id),
                })
                .filter_map(|entry| entry.plugin_id())
                .collect()
        };
        let mut count = 0usize;
        for plugin_id in targets {
            if self
                .terminate_plugin_instance(workspace_id, &plugin_id)
                .is_some()
            {
                count += 1;
            }
        }
        if count > 0 {
            self.notify_plugins_changed(workspace_id);
        }
        count
    }

    /// 批量重启：先按范围关闭插件，再按新位置批量启动（分屏预设切换承载形态使用）。
    pub fn restart_plugins_batch(
        &self,
        workspace_id: &WorkspaceId,
        scope: &PluginStopScope,
        items: Vec<BatchItem>,
    ) {
        self.stop_plugins(workspace_id, scope);
        self.start_plugins_batch(workspace_id, items);
    }

    // 记录批量启动里被跳过或失败的项。
    fn log_batch_skip(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        result: &str,
        detail: &str,
    ) {
        self.logger.log_system(
            "warn",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.batch",
            result,
            Some(detail),
        );
    }
}
