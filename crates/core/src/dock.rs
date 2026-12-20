//! 程序坞配置存储：读写 `.cogx/dock.json`，校验排序项并去重。
//!
//! 缺失或损坏按默认配置处理；无效的排序项在加载与保存时直接丢弃。

use std::path::Path;
use std::path::PathBuf;

use crate::contract::DockConfig;
use crate::contract::DockItem;
use crate::contract::DockItemKind;
use crate::contract::PluginId;
use crate::contract::PresetId;
use crate::file::load_json_or_default;
use crate::file::write_json_atomic;

/// 程序坞配置内存镜像与落盘路径。
#[derive(Debug, Clone)]
pub struct DockStore {
    /// `dock.json` 的落盘路径。
    path: PathBuf,
    /// 当前配置。
    config: DockConfig,
    /// 加载阶段发现损坏或无效记录时的警告，供上层记日志。
    load_warning: Option<String>,
}

impl DockStore {
    /// 从磁盘加载程序坞配置；缺失或损坏按默认配置处理。
    pub fn load(path: PathBuf) -> Self {
        let (mut config, load_warning) = load_json_or_default::<DockConfig>(&path, "dock file");
        config.items = sanitize_items(config.items);
        config.hidden = sanitize_items(config.hidden);
        Self {
            path,
            config,
            load_warning,
        }
    }

    /// 配置在磁盘上的位置。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 当前配置快照。
    pub fn config(&self) -> &DockConfig {
        &self.config
    }

    /// 加载阶段产生的警告文本。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 覆盖写入配置（过滤无效与重复排序项），写盘成功后更新内存。
    pub fn save(&mut self, next: DockConfig) -> anyhow::Result<DockConfig> {
        let mut sanitized = next;
        sanitized.items = sanitize_items(sanitized.items);
        sanitized.hidden = sanitize_items(sanitized.hidden);
        write_json_atomic(&self.path, &sanitized)?;
        self.config = sanitized.clone();
        Ok(sanitized)
    }
}

// 过滤非法标识与重复项，保持数组顺序。
fn sanitize_items(items: Vec<DockItem>) -> Vec<DockItem> {
    let mut result: Vec<DockItem> = Vec::new();
    for item in items {
        if !dock_item_valid(&item) {
            continue;
        }
        let duplicate = result
            .iter()
            .any(|existing| existing.kind == item.kind && existing.id == item.id);
        if duplicate {
            continue;
        }
        result.push(item);
    }
    result
}

// 插件项校验插件标识，预设项校验预设短 ID。
fn dock_item_valid(item: &DockItem) -> bool {
    match item.kind {
        DockItemKind::Plugin => PluginId::parse(&item.id).is_ok(),
        DockItemKind::Preset => PresetId::parse(&item.id).is_ok(),
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
