//! 工作区插件收藏清单：读写 `.cogx/plugins.json`，数组顺序即 Dock 顺序。
//!
//! 写入遵循先落盘再更新内存；缺失或损坏按空清单处理，单条无效只丢该条。

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::PluginEntry;
use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::fallback::parse_array_report;
use crate::error::CogxError;
use crate::file::write_atomic;

/// 收藏清单内存镜像；存在数组中的插件即视为已收藏。
#[derive(Debug, Clone)]
pub struct PluginStore {
    /// `plugins.json` 的落盘路径。
    path: PathBuf,
    /// 当前条目，顺序决定 Dock 顺序与批量启动顺序。
    entries: Vec<PluginEntry>,
    /// 加载阶段发现损坏或无效记录时的警告，供上层记日志。
    load_warning: Option<String>,
}

impl PluginStore {
    /// 从磁盘加载清单；缺失或损坏按空数组处理，单条无效只丢该条。
    pub fn load(path: PathBuf) -> Self {
        let mut store = Self {
            path,
            entries: Vec::new(),
            load_warning: None,
        };
        let raw = match fs::read_to_string(&store.path) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => return store,
            Err(error) => {
                store.load_warning = Some(format!(
                    "failed to read plugins file {}: {error}",
                    store.path.display()
                ));
                return store;
            }
        };
        let (entries, dropped) = match parse_array_report::<PluginEntry>(&raw) {
            Some(value) => value,
            None => {
                store.load_warning = Some(format!(
                    "plugins file is corrupted: {}",
                    store.path.display()
                ));
                return store;
            }
        };
        if dropped > 0 {
            store.load_warning = Some(format!(
                "dropped {dropped} invalid plugin record(s) from {}",
                store.path.display()
            ));
        }
        // 同一插件标识只保留第一条，避免重复记录把 Dock 撑出重复项。
        let mut deduped: Vec<PluginEntry> = Vec::new();
        for entry in entries {
            if deduped
                .iter()
                .any(|item| item.plugin_id() == entry.plugin_id())
            {
                continue;
            }
            deduped.push(entry);
        }
        store.entries = deduped;
        store
    }

    /// 清单在磁盘上的位置。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 当前全部条目，顺序即 Dock 顺序。
    pub fn entries(&self) -> &[PluginEntry] {
        &self.entries
    }

    /// 加载阶段产生的警告文本。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 按插件标识查收藏条目。
    pub fn entry(&self, plugin_id: &PluginId) -> Option<&PluginEntry> {
        self.entries
            .iter()
            .find(|item| item.plugin_id() == *plugin_id)
    }

    /// 收藏插件；已存在时保持原顺序与状态不变，新条目默认禁用。
    pub fn add_favorite(
        &mut self,
        source: SourceId,
        plugin_name: PluginName,
    ) -> anyhow::Result<()> {
        let plugin_id = PluginId::from_parts(&source, &plugin_name);
        if self.entry(&plugin_id).is_some() {
            return Ok(());
        }
        let mut next = self.entries.clone();
        next.push(PluginEntry {
            source,
            plugin_name,
            enabled: false,
            default_mode: None,
            open_with_workspace: false,
            navbar: None,
            auto_reload: false,
        });
        self.persist(&next)?;
        self.entries = next;
        Ok(())
    }

    /// 取消收藏；条目不存在时返回 false 且不写盘。
    pub fn remove_favorite(&mut self, plugin_id: &PluginId) -> anyhow::Result<bool> {
        let Some(index) = self
            .entries
            .iter()
            .position(|item| item.plugin_id() == *plugin_id)
        else {
            return Ok(false);
        };
        let mut next = self.entries.clone();
        next.remove(index);
        self.persist(&next)?;
        self.entries = next;
        Ok(true)
    }

    /// 设置启用状态；插件未收藏时返回 NOT_FOUND。
    pub fn set_enabled(&mut self, plugin_id: &PluginId, enabled: bool) -> anyhow::Result<()> {
        let Some(index) = self
            .entries
            .iter()
            .position(|item| item.plugin_id() == *plugin_id)
        else {
            return Err(CogxError::not_found("plugin is not favorited").into());
        };
        if self.entries[index].enabled == enabled {
            return Ok(());
        }
        let mut next = self.entries.clone();
        next[index].enabled = enabled;
        self.persist(&next)?;
        self.entries = next;
        Ok(())
    }

    /// 原子写回 `plugins.json`，落盘成功后才由调用方替换内存。
    fn persist(&self, entries: &[PluginEntry]) -> anyhow::Result<()> {
        let mut bytes = serde_json::to_vec_pretty(entries)?;
        bytes.push(b'\n');
        write_atomic(&self.path, &bytes)
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
