//! 快捷键运行时入口：事件目录汇总、绑定读写与插件全局事件分发。
//!
//! 绑定存储本身在 `crate::shortcut::ShortcutStore`；这里只做 Core 线程内的编排：
//! 把静态事件表与已加载工作区中插件的全局快捷键声明合并成可绑定目录，
//! 在更新时把当前目录与已保存行作为合法事件集合，并把插件全局事件推给运行中的实例。

use std::collections::BTreeMap;
use std::collections::HashSet;

use crate::CogxError;
use crate::contract::HOST_EVENT_SHORTCUT_CHANGED;
use crate::contract::PLUGIN_INTERNAL_SHORTCUT_EVENT;
use crate::contract::PluginId;
use crate::contract::PluginShortcutScope;
use crate::contract::ShortcutBinding;
use crate::contract::ShortcutConflictView;
use crate::contract::ShortcutEventView;
use crate::contract::ShortcutListResult;
use crate::contract::ShortcutScope;
use crate::contract::ShortcutUpdateParams;
use crate::contract::WorkspaceId;
use crate::lock_recover;
use crate::shortcut::parse_plugin_event_id;
use crate::shortcut::plugin_event_id;
use crate::shortcut::static_event_ids;
use crate::shortcut::static_event_views;
use serde_json::json;

use super::CoreRuntime;

impl CoreRuntime {
    /// 快捷键加载阶段的警告文本，供启动日志记录。
    pub fn shortcut_load_warning(&self) -> Option<String> {
        lock_recover(&self.shortcuts)
            .load_warning()
            .map(str::to_string)
    }

    /// 可绑定事件目录：静态宿主动作 + 已加载工作区中插件声明的全局事件。
    pub fn shortcut_events(&self) -> Vec<ShortcutEventView> {
        let mut events = static_event_views();
        let mut plugin_events: BTreeMap<String, ShortcutEventView> = BTreeMap::new();
        for runtime in self.workspace.runtimes().values() {
            for (plugin_id, scanned) in runtime.scanned_snapshot() {
                for shortcut in &scanned.meta.shortcuts {
                    if shortcut.scope != PluginShortcutScope::Global {
                        continue;
                    }
                    let id = plugin_event_id(plugin_id.as_str(), &shortcut.id);
                    plugin_events
                        .entry(id.clone())
                        .or_insert_with(|| ShortcutEventView {
                            id,
                            scope: ShortcutScope::Global,
                            group: "plugin".to_string(),
                            title: shortcut.title.clone(),
                            description: format!("来自插件 {} 的全局事件", scanned.meta.title),
                            recommended: shortcut.default.clone(),
                            plugin_id: Some(plugin_id.clone()),
                            plugin_name: Some(scanned.meta.title.clone()),
                        });
                }
            }
        }
        events.extend(plugin_events.into_values());
        events
    }

    /// 当前启用且至少有一个可用事件的全局快捷键行，供宿主注册系统热键。
    ///
    /// 插件未加载、被禁用或已卸载时，其事件不在事件目录中，对应的纯插件绑定行不占用系统热键；
    /// 同时绑定宿主动作的混合行只要还有可用事件就继续注册。
    pub fn shortcut_global_bindings(&self) -> Vec<ShortcutBinding> {
        let available: HashSet<String> = self
            .shortcut_events()
            .into_iter()
            .map(|event| event.id)
            .collect();
        lock_recover(&self.shortcuts)
            .enabled_global()
            .into_iter()
            .filter(|binding| binding.events.iter().any(|id| available.contains(id)))
            .collect()
    }

    /// 读取当前绑定与事件目录；冲突状态由宿主处理器按运行时结果补充。
    pub fn shortcut_list(&self) -> ShortcutListResult {
        let events = self.shortcut_events();
        let store = lock_recover(&self.shortcuts);
        ShortcutListResult {
            global: store.global(),
            in_app: store.in_app(),
            events,
            conflicts: Vec::new(),
        }
    }

    /// 保存快捷键绑定：校验通过并写盘后返回最新列表。
    pub fn shortcut_update(
        &self,
        params: ShortcutUpdateParams,
    ) -> anyhow::Result<ShortcutListResult> {
        let events = self.shortcut_events();
        let allowed_global = Self::allowed_global_events(&events);
        let allowed_in_app = static_event_ids(ShortcutScope::InApp);
        {
            let mut store = lock_recover(&self.shortcuts);
            let mut allowed_global = allowed_global;
            // 已保存的插件全局事件即使声明它的插件当前未加载，也允许原样保存，避免编辑别的行时丢失绑定。
            for binding in store.global() {
                for id in binding.events {
                    if parse_plugin_event_id(&id).is_some() {
                        allowed_global.insert(id);
                    }
                }
            }
            store.update(
                params.global,
                params.in_app,
                &allowed_global,
                &allowed_in_app,
            )?;
        }
        Ok(self.shortcut_list())
    }

    /// 恢复默认快捷键绑定并返回最新列表。
    pub fn shortcut_reset(&self) -> anyhow::Result<ShortcutListResult> {
        {
            let mut store = lock_recover(&self.shortcuts);
            store.reset()?;
        }
        Ok(self.shortcut_list())
    }

    /// 把最新绑定与宿主冲突状态推送给全部宿主窗口；序列化失败只记日志不中断。
    pub fn shortcut_broadcast(&self, conflicts: Vec<ShortcutConflictView>) {
        let mut result = self.shortcut_list();
        result.conflicts = conflicts;
        let data = match serde_json::to_value(result) {
            Ok(value) => value,
            Err(error) => {
                self.logger.log_system(
                    "error",
                    None,
                    None,
                    "shortcut.broadcast",
                    "SERIALIZE_FAILED",
                    Some(error.to_string().as_str()),
                );
                return;
            }
        };
        self.broadcast_host_event(HOST_EVENT_SHORTCUT_CHANGED, data);
    }

    /// 把插件全局事件分发给该插件当前运行的全部实例，返回送达的实例数。
    pub fn trigger_plugin_shortcut(&self, action_id: &str) -> anyhow::Result<u32> {
        let Some((plugin_id_raw, shortcut_id)) = parse_plugin_event_id(action_id) else {
            return Err(CogxError::invalid_argument("invalid plugin shortcut event id").into());
        };
        let plugin_id = PluginId::parse(plugin_id_raw)
            .map_err(|_| CogxError::invalid_argument("invalid plugin id in shortcut event"))?;
        let mut targets: Vec<(WorkspaceId, PluginId)> = Vec::new();
        {
            let tokens = lock_recover(&self.tokens);
            for entry in tokens.plugin_instances() {
                if entry.plugin_id().as_ref() != Some(&plugin_id) {
                    continue;
                }
                let Some(workspace_id) = entry.workspace_id().cloned() else {
                    continue;
                };
                let Some(entry_plugin_id) = entry.plugin_id() else {
                    continue;
                };
                let pair = (workspace_id, entry_plugin_id);
                if !targets.contains(&pair) {
                    targets.push(pair);
                }
            }
        }
        let delivered = targets.len() as u32;
        for (workspace_id, plugin_id) in targets {
            self.push_plugin_event_to_instance(
                &workspace_id,
                &plugin_id,
                PLUGIN_INTERNAL_SHORTCUT_EVENT,
                json!({ "id": shortcut_id }),
            );
        }
        Ok(delivered)
    }

    // 全局作用域合法事件集合：静态宿主事件 + 当前目录里插件声明的全局事件。
    fn allowed_global_events(events: &[ShortcutEventView]) -> std::collections::HashSet<String> {
        let mut allowed = static_event_ids(ShortcutScope::Global);
        for event in events {
            if event.scope == ShortcutScope::Global {
                allowed.insert(event.id.clone());
            }
        }
        allowed
    }
}
