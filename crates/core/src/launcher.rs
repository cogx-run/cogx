//! 程序启动器规则与存储：内置启动器、能力推断与 `launchers.json` 单写者；平台扫描与启动在 `src-tauri/src/platform/launcher`。
//!
//! `~/.cogx_global/launchers.json` 保存完整程序列表（扫描程序副本与手动添加项，含名称、图标、参数、能力与隐藏状态），
//! 修改与隐藏都直接写这份文件；`cache/launchers/` 只保存系统扫描快照与图标缓存。

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::CogxError;
use crate::contract::LauncherCacheView;
use crate::contract::LauncherView;
use crate::contract::host_api::LauncherUpdateParams;
use crate::file::{directory_stats, load_json_or_default, write_json_atomic};
use crate::time::now_unix_ms;

/// 程序启动器图标路由前缀：宿主域只读路由，指向缓存目录中的 PNG 图标。
pub const LAUNCHER_ICON_ROUTE_PREFIX: &str = "/__cogx_launcher_icon/";

/// 拼出程序启动器缓存图标的访问路径。
pub fn launcher_icon_route(launcher_id: &str) -> String {
    format!("{LAUNCHER_ICON_ROUTE_PREFIX}{launcher_id}.png")
}

/// 从请求路径解析启动器图标标识；非图标路由或非法标识返回 None。
pub fn parse_launcher_icon_path(path: &str) -> Option<String> {
    let rest = path.strip_prefix(LAUNCHER_ICON_ROUTE_PREFIX)?;
    let launcher_id = rest.strip_suffix(".png")?;
    if !is_valid_launcher_icon_id(launcher_id) {
        return None;
    }
    Some(launcher_id.to_string())
}

/// 启动器标识是否可作缓存图标文件名：只允许字母数字与 `.` `-` `_`。
pub fn is_valid_launcher_icon_id(value: &str) -> bool {
    if value.is_empty() || value.len() > 128 {
        return false;
    }
    value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
}

/// 扫描缓存落盘结构：扫描时间与扫描到的原始启动器列表（只作副本，不承载用户修改）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LauncherScanCache {
    #[serde(default)]
    scanned_at: i64,
    #[serde(default)]
    items: Vec<LauncherView>,
}

/// 汇总程序启动器扫描缓存：目录占用、扫描应用数量与最近扫描时间。
pub fn launcher_cache_summary(cache_dir: &Path) -> LauncherCacheView {
    let mut size_bytes: u64 = 0;
    if let Ok(metadata) = cogx_fs::symlink_metadata(cache_dir)
        && metadata.is_dir()
        && let Ok((bytes, _)) = directory_stats(cache_dir)
    {
        size_bytes = bytes;
    }
    let cache = load_json_or_default::<LauncherScanCache>(
        &cache_dir.join("launchers.json"),
        "launcher cache",
    )
    .0;
    LauncherCacheView {
        count: cache.items.len() as u64,
        size_bytes,
        updated_at: cache.scanned_at,
    }
}

/// 落盘的扫描程序记录：完整保存用户可编辑字段与隐藏状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredLauncher {
    #[serde(flatten)]
    view: LauncherView,
    #[serde(default)]
    hidden: bool,
}

/// 启动器落盘数据：扫描程序副本与手动添加项。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LauncherStoreData {
    #[serde(default)]
    scanned: Vec<StoredLauncher>,
    #[serde(default)]
    custom: Vec<LauncherView>,
}

/// 启动器存储：只由 CoreRuntime 单线程写入；程序列表以 `launchers.json` 为准，缓存目录只存扫描快照与图标。
pub struct LauncherStore {
    path: PathBuf,
    /// 扫描缓存目录：`cache/launchers`，图标在其下 `icons/`。
    cache_dir: PathBuf,
    data: LauncherStoreData,
    /// 扫描快照时间（Unix 毫秒）；缓存被清理后为空。
    cache_scanned_at: Option<i64>,
}

impl LauncherStore {
    /// 从磁盘加载程序列表与扫描缓存；旧数据中的重复扫描记录会合并为一条并追加来源。
    pub fn load(path: PathBuf, cache_dir: PathBuf) -> (Self, Option<String>) {
        let (mut data, warning) =
            load_json_or_default::<LauncherStoreData>(&path, "launcher store");
        let cache_path = cache_dir.join("launchers.json");
        let mut cache: Option<LauncherScanCache> = None;
        let mut cache_warning: Option<String> = None;
        if cogx_fs::metadata(&cache_path).is_ok() {
            let (parsed, parsed_warning) =
                load_json_or_default::<LauncherScanCache>(&cache_path, "launcher cache");
            if let Some(text) = parsed_warning {
                cache_warning = Some(text);
            } else {
                cache = Some(parsed);
            }
        }
        let (healed, changed) = heal_scanned(data.scanned);
        data.scanned = healed;
        let store = Self {
            path,
            cache_dir,
            data,
            cache_scanned_at: cache.map(|item| item.scanned_at),
        };
        if changed {
            let _ = store.persist(&store.data);
        }
        (store, warning.or(cache_warning))
    }

    /// 列出全部可用启动器：内置项、未隐藏的扫描项与手动添加项。
    pub fn list(&self) -> Vec<LauncherView> {
        let mut result = builtin_launchers();
        for entry in &self.data.scanned {
            if !entry.hidden {
                result.push(entry.view.clone());
            }
        }
        result.extend(self.data.custom.iter().cloned());
        result
    }

    /// 列出被隐藏的扫描程序。
    pub fn hidden_list(&self) -> Vec<LauncherView> {
        let mut result: Vec<LauncherView> = Vec::new();
        for entry in &self.data.scanned {
            if entry.hidden {
                result.push(entry.view.clone());
            }
        }
        result
    }

    /// 写入一次系统扫描结果：同目标程序先合并来源，再与落盘扫描记录对比——
    /// 新增的加入、消失的移除、已有保留用户编辑与隐藏状态；手动添加项不参与对比。
    pub fn sync_scanned(&mut self, fresh: Vec<LauncherView>) -> Vec<LauncherView> {
        let scanned_at = now_unix_ms();
        let fresh = merge_scanned(fresh);
        let existing: BTreeMap<String, StoredLauncher> = self
            .data
            .scanned
            .iter()
            .cloned()
            .map(|entry| (entry.view.launcher_id.clone(), entry))
            .collect();
        // 手动添加项优先，扫描结果里同目标的程序不再重复出现。
        let manual_keys: BTreeSet<String> = self
            .data
            .custom
            .iter()
            .map(|item| normalize_target_key(&item.target))
            .collect();
        let mut next_scanned: Vec<StoredLauncher> = Vec::new();
        for item in &fresh {
            if manual_keys.contains(&normalize_target_key(&item.target)) {
                continue;
            }
            if let Some(old) = existing.get(&item.launcher_id) {
                let mut kept = old.clone();
                // 旧记录缺少图标时用本次扫描提取到的图标补上。
                if kept.view.icon.is_none() {
                    kept.view.icon = item.icon.clone();
                }
                next_scanned.push(kept);
            } else {
                next_scanned.push(StoredLauncher {
                    view: item.clone(),
                    hidden: false,
                });
            }
        }
        let mut next = self.data.clone();
        next.scanned = next_scanned;
        let _ = self.persist(&next);
        self.data = next;
        self.cache_scanned_at = Some(scanned_at);
        let _ = self.persist_scan_cache(scanned_at, &fresh);
        self.list()
    }

    /// 取消隐藏扫描程序：把落盘记录的隐藏标记改回未隐藏；原本未隐藏返回 false。
    pub fn unhide(&mut self, launcher_id: &str) -> anyhow::Result<bool> {
        let index = self
            .data
            .scanned
            .iter()
            .position(|entry| entry.view.launcher_id == launcher_id);
        let Some(index) = index else {
            return Ok(false);
        };
        if !self.data.scanned[index].hidden {
            return Ok(false);
        }
        let mut next = self.data.clone();
        next.scanned[index].hidden = false;
        self.persist(&next)?;
        self.data = next;
        Ok(true)
    }

    /// 最近一次系统扫描时间（Unix 毫秒）；缓存被清理后返回 None。
    pub fn scanned_at(&self) -> Option<i64> {
        self.cache_scanned_at
    }

    /// 是否已有可用的扫描快照；缓存被清理后返回 false，前端会重新触发扫描。
    pub fn has_scanned(&self) -> bool {
        self.cache_scanned_at.is_some()
    }

    /// 清理扫描缓存目录（快照与图标），返回释放字节数；`launchers.json` 中的程序列表保持不变。
    pub fn clear_scanned_cache(&mut self) -> u64 {
        let freed = match cogx_fs::symlink_metadata(&self.cache_dir) {
            Ok(metadata) if metadata.is_dir() => {
                let bytes = directory_stats(&self.cache_dir)
                    .map(|(bytes, _)| bytes)
                    .unwrap_or(0);
                let _ = cogx_fs::remove_dir_all(&self.cache_dir);
                bytes
            }
            _ => 0,
        };
        self.reset_scanned();
        freed
    }

    /// 仅清空内存中的扫描快照时间（缓存目录已被整体清空时使用）。
    pub fn reset_scanned(&mut self) {
        self.cache_scanned_at = None;
    }

    // 把原始扫描结果写入缓存快照；目录不存在时先创建。
    fn persist_scan_cache(&self, scanned_at: i64, items: &[LauncherView]) -> anyhow::Result<()> {
        cogx_fs::create_dir_all(&self.cache_dir)?;
        let cache = LauncherScanCache {
            scanned_at,
            items: items.to_vec(),
        };
        write_json_atomic(&self.cache_dir.join("launchers.json"), &cache)?;
        Ok(())
    }

    /// 按标识查找单个可见启动器（内置、未隐藏扫描项或手动项）。
    pub fn find(&self, launcher_id: &str) -> Option<LauncherView> {
        for base in builtin_launchers() {
            if base.launcher_id == launcher_id {
                return Some(base);
            }
        }
        for entry in &self.data.scanned {
            if !entry.hidden && entry.view.launcher_id == launcher_id {
                return Some(entry.view.clone());
            }
        }
        for item in &self.data.custom {
            if item.launcher_id == launcher_id {
                return Some(item.clone());
            }
        }
        None
    }

    /// 手动添加启动器记录：同目标已存在时拒绝；先写盘再更新内存。
    pub fn add(&mut self, record: LauncherView) -> anyhow::Result<LauncherView> {
        let key = normalize_target_key(&record.target);
        let mut known: Vec<LauncherView> = builtin_launchers();
        known.extend(self.data.scanned.iter().map(|entry| entry.view.clone()));
        known.extend(self.data.custom.iter().cloned());
        for existing in known {
            if normalize_target_key(&existing.target) == key {
                return Err(CogxError::invalid_argument(format!(
                    "launcher already exists: {}",
                    existing.name
                ))
                .into());
            }
        }
        let mut next = self.data.clone();
        next.custom.push(record.clone());
        self.persist(&next)?;
        self.data = next;
        Ok(record)
    }

    /// 更新启动器名称、图标、参数与能力：直接修改落盘记录并保存。
    pub fn update(&mut self, params: &LauncherUpdateParams) -> anyhow::Result<LauncherView> {
        let has_field = params.name.is_some()
            || params.icon.is_some()
            || params.args.is_some()
            || params.open_directory.is_some()
            || params.open_files.is_some();
        if !has_field {
            return Err(CogxError::invalid_argument(
                "launcher.update requires at least one field to update",
            )
            .into());
        }
        let mut next = self.data.clone();
        let target: &mut LauncherView = if let Some(item) = next
            .custom
            .iter_mut()
            .find(|item| item.launcher_id == params.launcher_id)
        {
            item
        } else if let Some(entry) = next
            .scanned
            .iter_mut()
            .find(|entry| entry.view.launcher_id == params.launcher_id)
        {
            &mut entry.view
        } else {
            if builtin_launchers()
                .iter()
                .any(|item| item.launcher_id == params.launcher_id)
            {
                return Err(
                    CogxError::invalid_argument("builtin launcher cannot be modified").into(),
                );
            }
            return Err(CogxError::not_found(format!(
                "launcher not found: {}",
                params.launcher_id
            ))
            .into());
        };
        if let Some(name) = &params.name {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err(CogxError::invalid_argument("launcher name must not be empty").into());
            }
            target.name = trimmed.to_string();
        }
        if let Some(icon) = &params.icon {
            let trimmed = icon.trim();
            target.icon = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
        }
        if let Some(args) = &params.args {
            target.args = args.trim().to_string();
        }
        if let Some(value) = params.open_directory {
            target.open_directory = value;
        }
        if let Some(values) = &params.open_files {
            target.open_files = normalize_extensions(values);
        }
        let updated = target.clone();
        self.persist(&next)?;
        self.data = next;
        Ok(updated)
    }

    /// 隐藏或删除启动器：扫描项把隐藏标记置为 true，手动项从落盘记录移除，内置项拒绝。
    pub fn delete(&mut self, launcher_id: &str) -> anyhow::Result<bool> {
        if builtin_launchers()
            .iter()
            .any(|item| item.launcher_id == launcher_id)
        {
            return Err(CogxError::invalid_argument("builtin launcher cannot be deleted").into());
        }
        let mut next = self.data.clone();
        if let Some(index) = next
            .custom
            .iter()
            .position(|item| item.launcher_id == launcher_id)
        {
            next.custom.remove(index);
            self.persist(&next)?;
            self.data = next;
            return Ok(true);
        }
        let Some(index) = next
            .scanned
            .iter()
            .position(|entry| entry.view.launcher_id == launcher_id)
        else {
            return Ok(false);
        };
        if next.scanned[index].hidden {
            return Ok(false);
        }
        next.scanned[index].hidden = true;
        self.persist(&next)?;
        self.data = next;
        Ok(true)
    }

    // 原子写回启动器配置文件，目录不存在时先创建。
    fn persist(&self, data: &LauncherStoreData) -> anyhow::Result<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            cogx_fs::create_dir_all(parent)?;
        }
        write_json_atomic(&self.path, data)?;
        Ok(())
    }
}

mod rules;

use rules::heal_scanned;

pub use rules::builtin_launchers;
pub use rules::infer_capabilities;
pub use rules::merge_launcher;
pub use rules::merge_scanned;
pub use rules::normalize_extensions;
pub use rules::normalize_target_key;

#[cfg(test)]
mod tests;
