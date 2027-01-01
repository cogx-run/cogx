//! 工作区插件添加到工作区清单：读写 `.cogx/plugins.json`，数组顺序即批量启动顺序。
//!
//! 写入遵循先落盘再更新内存；缺失或损坏按空清单处理，单条无效只丢该条。

use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::PluginEntry;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::error::CogxError;
use crate::file::load_json_array_file;
use crate::file::write_json_atomic;

/// 插件清单补丁：未提供的字段保持不变，一次写入完成多字段更新。
#[derive(Debug, Clone, Default)]
pub struct PluginPatch {
    /// 是否已添加到工作区；不传表示不改。
    pub added: Option<bool>,
    /// 是否启用；不传表示不改。
    pub enabled: Option<bool>,
    /// 是否开启源码变化自动重载；不传表示不改。
    pub auto_reload: Option<bool>,
    /// 导航栏用户覆盖值；不传表示不改。
    pub navbar: Option<bool>,
    /// 默认运行形态；外层 `Some(None)` 表示清空覆盖。
    pub default_mode: Option<Option<PluginMode>>,
}

/// 应用插件补丁后的变更摘要：供调用方决定结束实例、推送注入与写日志。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PluginPatchOutcome {
    /// 是否有字段实际发生变化并写盘。
    pub changed: bool,
    /// 是否取消了原有工作区添加（需要结束运行实例）。
    pub added_cleared: bool,
    /// 补丁是否要求禁用（需要结束运行实例）。
    pub disabled: bool,
}

/// 添加到工作区清单内存镜像；条目的 `added` 字段决定是否添加到工作区，另承载内置插件的禁用覆盖记录。
#[derive(Debug, Clone)]
pub struct PluginStore {
    /// `plugins.json` 的落盘路径。
    path: PathBuf,
    /// 当前条目，顺序决定批量启动顺序；Dock 排列由 `dock.json` 决定。
    entries: Vec<PluginEntry>,
    /// 加载阶段发现损坏或无效记录时的警告，供上层记日志。
    load_warning: Option<String>,
}

impl PluginStore {
    /// 从磁盘加载清单；缺失或损坏按空数组处理，单条无效只丢该条。
    pub fn load(path: PathBuf) -> Self {
        let (entries, load_warning) = load_json_array_file::<PluginEntry>(&path, "plugins file");
        // 同一插件标识只保留第一条，避免重复记录撑出重复项。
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
        Self {
            path,
            entries: deduped,
            load_warning,
        }
    }

    /// 清单在磁盘上的位置。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 当前全部条目，顺序即批量启动顺序。
    pub fn entries(&self) -> &[PluginEntry] {
        &self.entries
    }

    /// 加载阶段产生的警告文本。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 按插件标识查添加到工作区条目。
    pub fn entry(&self, plugin_id: &PluginId) -> Option<&PluginEntry> {
        self.entries
            .iter()
            .find(|item| item.plugin_id() == *plugin_id)
    }

    /// 添加到工作区插件；已存在时只把 `added` 置真并保持顺序与其它状态。
    ///
    /// 新条目默认禁用；内置插件默认启用，添加到工作区不会把它关掉。统一走 `apply_patch`，
    /// 避免与多字段补丁各自维护一套默认值与落盘逻辑。
    pub fn add_to_workspace(
        &mut self,
        source: SourceId,
        plugin_name: PluginName,
    ) -> anyhow::Result<()> {
        let plugin_id = PluginId::from_parts(&source, &plugin_name);
        let patch = PluginPatch {
            added: Some(true),
            ..PluginPatch::default()
        };
        self.apply_patch(&plugin_id, &patch)?;
        Ok(())
    }

    /// 删除插件在清单中的全部记录（删除私有插件时使用）；不存在时静默成功。
    pub fn remove_entry(&mut self, plugin_id: &PluginId) -> anyhow::Result<bool> {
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

    /// 校对插件源码：源码不在本机的非内置已添加插件改为未添加，保留记录与偏好。
    ///
    /// 只处理 `added=true` 且来源不是内置的条目；扫描结果中仍存在的插件保持不变。
    /// 有变化时原子写盘一次，写盘失败不改内存；返回被修整的条数。
    pub fn mark_missing_plugins_unadded(
        &mut self,
        scanned: &HashSet<PluginId>,
    ) -> anyhow::Result<usize> {
        let mut next = self.entries.clone();
        let mut changed = 0usize;
        for entry in &mut next {
            if !entry.added || entry.source.is_built_in() {
                continue;
            }
            if scanned.contains(&entry.plugin_id()) {
                continue;
            }
            entry.added = false;
            changed += 1;
        }
        if changed == 0 {
            return Ok(0);
        }
        self.persist(&next)?;
        self.entries = next;
        Ok(changed)
    }

    /// 一次应用多字段补丁：按添加到工作区、启用、自动重载、导航栏、默认形态顺序计算，
    /// 有变化时只写盘一次；任一字段校验失败时不写盘。
    pub fn apply_patch(
        &mut self,
        plugin_id: &PluginId,
        patch: &PluginPatch,
    ) -> anyhow::Result<PluginPatchOutcome> {
        let source = plugin_id.source()?;
        let plugin_name = plugin_id.plugin_name()?;
        let mut next = self.entries.clone();
        let mut changed = false;
        let mut added_cleared = false;

        if let Some(added) = patch.added {
            if added {
                match entry_index(&next, plugin_id) {
                    Some(index) => {
                        if !next[index].added {
                            next[index].added = true;
                            changed = true;
                        }
                    }
                    None => {
                        let mut entry = default_entry(source.clone(), plugin_name.clone());
                        entry.added = true;
                        next.push(entry);
                        changed = true;
                    }
                }
            } else if let Some(index) = entry_index(&next, plugin_id)
                && next[index].added
            {
                added_cleared = true;
                changed = true;
                let keep_disabled_record = next[index].source.is_built_in() && !next[index].enabled;
                if keep_disabled_record {
                    next[index].added = false;
                } else {
                    next.remove(index);
                }
            }
        }

        if let Some(enabled) = patch.enabled {
            if let Some(index) = entry_index(&next, plugin_id) {
                if next[index].enabled != enabled {
                    next[index].enabled = enabled;
                    changed = true;
                }
            } else if !source.is_built_in() {
                return Err(CogxError::not_found("plugin is not added").into());
            } else if !enabled {
                let mut entry = default_entry(source.clone(), plugin_name.clone());
                entry.enabled = false;
                next.push(entry);
                changed = true;
            }
        }

        if let Some(auto_reload) = patch.auto_reload {
            let Some(index) = entry_index(&next, plugin_id) else {
                return Err(CogxError::not_found("plugin is not added").into());
            };
            if next[index].auto_reload != auto_reload {
                next[index].auto_reload = auto_reload;
                changed = true;
            }
        }

        if let Some(navbar) = patch.navbar {
            match entry_index(&next, plugin_id) {
                Some(index) => {
                    if next[index].navbar != Some(navbar) {
                        next[index].navbar = Some(navbar);
                        changed = true;
                    }
                }
                None => {
                    let mut entry = default_entry(source.clone(), plugin_name.clone());
                    entry.navbar = Some(navbar);
                    next.push(entry);
                    changed = true;
                }
            }
        }

        if let Some(mode) = patch.default_mode {
            match entry_index(&next, plugin_id) {
                Some(index) => {
                    if next[index].default_mode != mode {
                        next[index].default_mode = mode;
                        changed = true;
                    }
                }
                None if source.is_built_in() => {
                    let mut entry = default_entry(source.clone(), plugin_name.clone());
                    entry.default_mode = mode;
                    next.push(entry);
                    changed = true;
                }
                None => {
                    return Err(CogxError::not_found("plugin is not added").into());
                }
            }
        }

        if changed {
            self.persist(&next)?;
            self.entries = next;
        }
        Ok(PluginPatchOutcome {
            changed,
            added_cleared,
            disabled: patch.enabled == Some(false),
        })
    }

    /// 原子写回 `plugins.json`，落盘成功后才由调用方替换内存。
    fn persist(&self, entries: &[PluginEntry]) -> anyhow::Result<()> {
        write_json_atomic(&self.path, &entries)
    }
}

// 新建条目的默认值：未添加到工作区、内置默认启用，其余开关关闭。
fn default_entry(source: SourceId, plugin_name: PluginName) -> PluginEntry {
    let enabled = source.is_built_in();
    PluginEntry {
        source,
        plugin_name,
        source_url: None,
        added: false,
        enabled,
        default_mode: None,
        navbar: None,
        auto_reload: false,
    }
}

// 按插件标识查找条目下标。
fn entry_index(entries: &[PluginEntry], plugin_id: &PluginId) -> Option<usize> {
    entries
        .iter()
        .position(|item| item.plugin_id() == *plugin_id)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
