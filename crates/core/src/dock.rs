//! 插件坞配置存储：读写 `.cogx/dock.json`，校验排序项、分类标签与归属并去重。
//!
//! 缺失或损坏按默认配置处理；无效的排序项、分类与归属在加载与保存时直接丢弃。

use std::path::Path;
use std::path::PathBuf;

use crate::contract::DOCK_DEFAULT_CATEGORY_IDS;
use crate::contract::DockCategory;
use crate::contract::DockConfig;
use crate::contract::DockItem;
use crate::contract::DockItemCategory;
use crate::contract::DockItemKind;
use crate::contract::PluginId;
use crate::contract::PresetId;
use crate::contract::default_dock_category_order;
use crate::file::load_json_or_default;
use crate::file::write_json_atomic;

/// 分类名称最大字符数。
const CATEGORY_NAME_MAX_CHARS: usize = 32;
/// 分类标识最大字符数。
const CATEGORY_ID_MAX_CHARS: usize = 64;
/// 启动器标识最大字符数。
const LAUNCHER_ID_MAX_CHARS: usize = 128;

/// 插件坞配置内存镜像与落盘路径。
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
    /// 从磁盘加载插件坞配置；缺失或损坏按默认配置处理。
    pub fn load(path: PathBuf) -> Self {
        let (config, load_warning) = load_json_or_default::<DockConfig>(&path, "dock file");
        Self {
            path,
            config: sanitize_config(config),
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

    /// 覆盖写入配置（过滤无效项与重复项），写盘成功后更新内存。
    pub fn save(&mut self, next: DockConfig) -> anyhow::Result<DockConfig> {
        let sanitized = sanitize_config(next);
        write_json_atomic(&self.path, &sanitized)?;
        self.config = sanitized.clone();
        Ok(sanitized)
    }
}

// 统一清洗整份配置：排序项、隐藏项、分类、顺序、归属与折叠集合。
fn sanitize_config(mut config: DockConfig) -> DockConfig {
    config.items = sanitize_items(config.items);
    config.hidden = sanitize_items(config.hidden);
    config.categories = sanitize_categories(config.categories);
    let custom_ids: Vec<String> = config
        .categories
        .iter()
        .map(|category| category.category_id.clone())
        .collect();
    config.category_order = sanitize_category_order(config.category_order, &custom_ids);
    config.assignments = sanitize_assignments(config.assignments, &custom_ids);
    config.collapsed = sanitize_collapsed(config.collapsed, &custom_ids);
    config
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

// 插件项校验插件标识，预设项校验预设短 ID，启动器项校验标识字符集。
fn dock_item_valid(item: &DockItem) -> bool {
    match item.kind {
        DockItemKind::Plugin => PluginId::parse(&item.id).is_ok(),
        DockItemKind::Preset => PresetId::parse(&item.id).is_ok(),
        DockItemKind::Launcher => is_valid_launcher_id(&item.id),
    }
}

// 启动器标识校验：非空、限长、只含字母数字与 `.` `-` `_`。
fn is_valid_launcher_id(value: &str) -> bool {
    if value.is_empty() || value.len() > LAUNCHER_ID_MAX_CHARS {
        return false;
    }
    value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
}

// 分类清洗：名称去空白后非空且限长，标识合法，标识与名称各自去重。
fn sanitize_categories(categories: Vec<DockCategory>) -> Vec<DockCategory> {
    let mut result: Vec<DockCategory> = Vec::new();
    for category in categories {
        let category_id = category.category_id.trim().to_string();
        let name = category.name.trim().to_string();
        if !is_valid_category_id(&category_id) {
            continue;
        }
        if name.is_empty() || name.chars().count() > CATEGORY_NAME_MAX_CHARS {
            continue;
        }
        let duplicated = result.iter().any(|existing| {
            existing.category_id == category_id || existing.name.eq_ignore_ascii_case(&name)
        });
        if duplicated {
            continue;
        }
        result.push(DockCategory { category_id, name });
    }
    result
}

// 自定义分类标识校验：非空、限长、只含字母数字与 `.` `-` `_`，且不能占用默认分类标识。
fn is_valid_category_id(value: &str) -> bool {
    if value.is_empty() || value.len() > CATEGORY_ID_MAX_CHARS {
        return false;
    }
    if DOCK_DEFAULT_CATEGORY_IDS.contains(&value) {
        return false;
    }
    value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
}

// 分类顺序清洗：只保留默认 4 类与自定义分类标识，去重后补齐缺失的默认分类与自定义分类；旧数据里的 hidden 会被丢弃。
fn sanitize_category_order(order: Vec<String>, custom_ids: &[String]) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for id in order {
        let known = DOCK_DEFAULT_CATEGORY_IDS.contains(&id.as_str())
            || custom_ids.iter().any(|custom| custom == &id);
        if !known || result.contains(&id) {
            continue;
        }
        result.push(id);
    }
    for id in default_dock_category_order() {
        if !result.contains(&id) {
            result.push(id);
        }
    }
    for id in custom_ids {
        if !result.contains(id) {
            result.push(id.clone());
        }
    }
    result
}

// 归属清洗：条目必须合法，分类必须存在于自定义分类中，同一条目只保留首条归属（单选独占）。
fn sanitize_assignments(
    assignments: Vec<DockItemCategory>,
    custom_ids: &[String],
) -> Vec<DockItemCategory> {
    let mut result: Vec<DockItemCategory> = Vec::new();
    for assignment in assignments {
        if !dock_item_valid(&assignment.item) {
            continue;
        }
        if !custom_ids.iter().any(|id| id == &assignment.category_id) {
            continue;
        }
        let duplicated = result
            .iter()
            .any(|existing| existing.item == assignment.item);
        if duplicated {
            continue;
        }
        result.push(assignment);
    }
    result
}

// 折叠集合清洗：只保留默认分类与自定义分类标识并去重。
fn sanitize_collapsed(collapsed: Vec<String>, custom_ids: &[String]) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for id in collapsed {
        let known = DOCK_DEFAULT_CATEGORY_IDS.contains(&id.as_str())
            || custom_ids.iter().any(|custom| custom == &id);
        if !known || result.contains(&id) {
            continue;
        }
        result.push(id);
    }
    result
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
