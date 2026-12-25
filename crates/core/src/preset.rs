//! 场景预设存储与校验：读写 `.cogx/presets.json`，分配预设短 ID 并校验槽位。
//!
//! 缺失或损坏按空数组处理；单条无效只丢该条；同一预设内插件不得重复。

use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::PluginId;
use crate::contract::Preset;
use crate::contract::PresetId;
use crate::contract::PresetInput;
use crate::error::CogxError;
use crate::file::load_json_array_file;
use crate::file::write_json_atomic;

/// 预设名称最大字符数。
pub const MAX_PRESET_NAME_LEN: usize = 120;

/// 校验普通槽不能放 Weblet 插件；`is_weblet` 由调用方根据扫描结果判定。
pub fn validate_weblet_slot_placement<F>(input: &PresetInput, is_weblet: F) -> anyhow::Result<()>
where
    F: Fn(&PluginId) -> bool,
{
    for slot in &input.panel_slots {
        let Some(plugin_id) = slot else {
            continue;
        };
        if is_weblet(plugin_id) {
            return Err(CogxError::invalid_argument(
                "weblet plugin can only be placed in solo slots",
            )
            .into());
        }
    }
    Ok(())
}

/// 场景预设清单内存镜像；数组顺序即预设列表顺序。
#[derive(Debug, Clone)]
pub struct PresetStore {
    /// `presets.json` 的落盘路径。
    path: PathBuf,
    /// 当前预设，顺序即列表顺序。
    presets: Vec<Preset>,
    /// 加载阶段发现损坏或无效记录时的警告，供上层记日志。
    load_warning: Option<String>,
}

impl PresetStore {
    /// 从磁盘加载预设清单；缺失或损坏按空数组处理，单条无效只丢该条。
    pub fn load(path: PathBuf) -> Self {
        let (raw, mut load_warning) = load_json_array_file::<Preset>(&path, "presets file");
        let mut presets: Vec<Preset> = Vec::new();
        let mut dropped = 0usize;
        for item in raw {
            let Some(sanitized) = sanitize_loaded(item) else {
                dropped += 1;
                continue;
            };
            if presets
                .iter()
                .any(|existing| existing.preset_id == sanitized.preset_id)
            {
                dropped += 1;
                continue;
            }
            presets.push(sanitized);
        }
        if dropped > 0 && load_warning.is_none() {
            load_warning = Some(format!(
                "dropped {dropped} invalid preset record(s) from {}",
                path.display()
            ));
        }
        Self {
            path,
            presets,
            load_warning,
        }
    }

    /// 清单在磁盘上的位置。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 当前全部预设，顺序即列表顺序。
    pub fn presets(&self) -> &[Preset] {
        &self.presets
    }

    /// 按预设短 ID 查找。
    pub fn get(&self, preset_id: &PresetId) -> Option<&Preset> {
        self.presets
            .iter()
            .find(|item| &item.preset_id == preset_id)
    }

    /// 加载阶段产生的警告文本。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 新建或更新预设：`preset_id` 为空时分配最小可用的 `p-xx`，写盘成功后更新内存。
    pub fn save(&mut self, input: PresetInput) -> anyhow::Result<Preset> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(CogxError::invalid_argument("preset name must not be empty").into());
        }
        if name.chars().count() > MAX_PRESET_NAME_LEN {
            return Err(CogxError::invalid_argument(format!(
                "preset name must be at most {MAX_PRESET_NAME_LEN} characters"
            ))
            .into());
        }
        let slot_count = input.layout.slot_count();
        if input.panel_slots.len() != slot_count {
            return Err(CogxError::invalid_argument(format!(
                "panel slots must have {slot_count} entries for the selected layout"
            ))
            .into());
        }
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for plugin_id in input.panel_slots.iter().flatten() {
            if !seen.insert(plugin_id.as_str().to_string()) {
                return Err(CogxError::invalid_argument(
                    "a plugin can only appear once in a preset",
                )
                .into());
            }
        }
        for plugin_id in &input.solo_slots {
            if !seen.insert(plugin_id.as_str().to_string()) {
                return Err(CogxError::invalid_argument(
                    "a plugin can only appear once in a preset",
                )
                .into());
            }
        }
        let preset_id = match input.preset_id {
            Some(existing) => {
                if self.get(&existing).is_none() {
                    return Err(CogxError::not_found("preset not found").into());
                }
                existing
            }
            None => {
                let used: Vec<PresetId> = self
                    .presets
                    .iter()
                    .map(|item| item.preset_id.clone())
                    .collect();
                PresetId::allocate(&used)?
            }
        };
        let preset = Preset {
            preset_id,
            name,
            mode: input.mode,
            layout: input.layout,
            panel_slots: input.panel_slots,
            solo_slots: input.solo_slots,
        };
        let mut next = self.presets.clone();
        match next
            .iter()
            .position(|item| item.preset_id == preset.preset_id)
        {
            Some(index) => next[index] = preset.clone(),
            None => next.push(preset.clone()),
        }
        write_json_atomic(&self.path, &next)?;
        self.presets = next;
        Ok(preset)
    }

    /// 删除预设；不存在返回 false 且不写盘。
    pub fn delete(&mut self, preset_id: &PresetId) -> anyhow::Result<bool> {
        let Some(index) = self
            .presets
            .iter()
            .position(|item| &item.preset_id == preset_id)
        else {
            return Ok(false);
        };
        let mut next = self.presets.clone();
        next.remove(index);
        write_json_atomic(&self.path, &next)?;
        self.presets = next;
        Ok(true)
    }
}

// 加载时的宽松修正：槽位长度对齐布局，重复插件只保留第一次出现，名字为空丢弃。
fn sanitize_loaded(mut preset: Preset) -> Option<Preset> {
    preset.name = preset.name.trim().to_string();
    if preset.name.is_empty() {
        return None;
    }
    let slot_count = preset.layout.slot_count();
    preset.panel_slots.resize(slot_count, None);
    preset.panel_slots.truncate(slot_count);
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for slot in &mut preset.panel_slots {
        if let Some(plugin_id) = slot
            && !seen.insert(plugin_id.as_str().to_string())
        {
            *slot = None;
        }
    }
    let mut solo_slots: Vec<crate::contract::PluginId> = Vec::new();
    for plugin_id in preset.solo_slots {
        if !seen.insert(plugin_id.as_str().to_string()) {
            continue;
        }
        solo_slots.push(plugin_id);
    }
    preset.solo_slots = solo_slots;
    Some(preset)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
