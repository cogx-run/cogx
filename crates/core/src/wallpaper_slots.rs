//! 全局壁纸槽位存储：读写 `~/.cogx_global/wallpaper.json`，保存各显示器目标、运行状态与轮转游标。
//!
//! 缺失或损坏按空配置处理；写盘先落盘成功再更新内存。

use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::contract::WallpaperSlotTarget;
use crate::file::load_json_or_default;
use crate::file::write_json_atomic;

/// 单个显示器槽位的持久化配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WallpaperSlotConfig {
    /// 稳定显示器标识。
    pub display_id: String,
    /// 槽位选中的目标；未选择为空。
    #[serde(default)]
    pub target: Option<WallpaperSlotTarget>,
    /// 是否处于运行状态（应用启动时按此恢复）。
    #[serde(default)]
    pub running: bool,
}

/// `wallpaper.json` 的完整落盘结构。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
struct WallpaperSlotsFile {
    /// 上一次通过快捷方式分配过的槽位序号（1 起）；0 表示尚未分配。
    #[serde(default)]
    last_slot: u32,
    /// 各显示器槽位配置。
    #[serde(default)]
    slots: Vec<WallpaperSlotConfig>,
}

/// 全局壁纸槽位内存镜像与落盘路径。
#[derive(Debug, Clone)]
pub struct WallpaperSlotsStore {
    /// `wallpaper.json` 的落盘路径。
    path: PathBuf,
    /// 当前槽位状态。
    data: WallpaperSlotsFile,
    /// 加载阶段发现损坏时的警告文本，供上层记日志。
    load_warning: Option<String>,
}

impl WallpaperSlotsStore {
    /// 从磁盘加载槽位状态；缺失或损坏按空配置处理。
    pub fn load(path: PathBuf) -> Self {
        let (data, load_warning) =
            load_json_or_default::<WallpaperSlotsFile>(&path, "wallpaper slots file");
        Self {
            path,
            data,
            load_warning,
        }
    }

    /// 配置文件路径。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 加载阶段产生的警告文本。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 最近一次快捷启动分配过的槽位序号（1 起）；0 表示尚未分配。
    pub fn last_slot(&self) -> u32 {
        self.data.last_slot
    }

    /// 全部槽位配置快照。
    pub fn slots(&self) -> &[WallpaperSlotConfig] {
        &self.data.slots
    }

    /// 按显示器标识查找槽位配置。
    pub fn slot(&self, display_id: &str) -> Option<&WallpaperSlotConfig> {
        self.data
            .slots
            .iter()
            .find(|slot| slot.display_id == display_id)
    }

    /// 更新指定显示器的目标选择；未选目标且未运行时移除槽位记录。
    pub fn set_target(
        &mut self,
        display_id: &str,
        target: Option<WallpaperSlotTarget>,
    ) -> anyhow::Result<()> {
        let mut next = self.data.clone();
        if let Some(index) = next
            .slots
            .iter()
            .position(|slot| slot.display_id == display_id)
        {
            next.slots[index].target = target;
            if next.slots[index].target.is_none() && !next.slots[index].running {
                next.slots.remove(index);
            }
        } else if let Some(target) = target {
            next.slots.push(WallpaperSlotConfig {
                display_id: display_id.to_string(),
                target: Some(target),
                running: false,
            });
        }
        self.persist(next)
    }

    /// 设置指定显示器的运行标记；没有目标时忽略。
    pub fn set_running(&mut self, display_id: &str, running: bool) -> anyhow::Result<()> {
        let mut next = self.data.clone();
        let Some(index) = next
            .slots
            .iter()
            .position(|slot| slot.display_id == display_id)
        else {
            return Ok(());
        };
        if next.slots[index].target.is_none() {
            return Ok(());
        }
        if next.slots[index].running == running {
            return Ok(());
        }
        next.slots[index].running = running;
        self.persist(next)
    }

    /// 更新轮转游标（1 起的槽位序号）；写盘前不改变内存。
    pub fn set_last_slot(&mut self, index: u32) -> anyhow::Result<()> {
        if self.data.last_slot == index {
            return Ok(());
        }
        let mut next = self.data.clone();
        next.last_slot = index;
        self.persist(next)
    }

    /// 一次性写入目标与运行标记，并可选推进轮转游标。
    pub fn assign_slot(
        &mut self,
        display_id: &str,
        target: WallpaperSlotTarget,
        last_slot: Option<u32>,
    ) -> anyhow::Result<()> {
        let mut next = self.data.clone();
        if let Some(index) = next
            .slots
            .iter()
            .position(|slot| slot.display_id == display_id)
        {
            next.slots[index].target = Some(target);
            next.slots[index].running = true;
        } else {
            next.slots.push(WallpaperSlotConfig {
                display_id: display_id.to_string(),
                target: Some(target),
                running: true,
            });
        }
        if let Some(value) = last_slot {
            next.last_slot = value;
        }
        self.persist(next)
    }

    /// 清空指定显示器的目标与运行状态。
    pub fn clear_slot(&mut self, display_id: &str) -> anyhow::Result<()> {
        let mut next = self.data.clone();
        let before = next.slots.len();
        next.slots.retain(|slot| slot.display_id != display_id);
        if next.slots.len() == before {
            return Ok(());
        }
        self.persist(next)
    }

    /// 清空所有满足条件的槽位（插件/预设被删除、禁用或工作区注销时调用）。
    pub fn clear_matching<F>(&mut self, matcher: F) -> anyhow::Result<()>
    where
        F: Fn(&WallpaperSlotConfig) -> bool,
    {
        let mut next = self.data.clone();
        let before = next.slots.len();
        next.slots.retain(|slot| !matcher(slot));
        if next.slots.len() == before {
            return Ok(());
        }
        self.persist(next)
    }

    /// 把所有槽位的运行标记清零（应用启动时显示器缺失或插件不可用）。
    pub fn clear_running_flags(&mut self) -> anyhow::Result<()> {
        let mut next = self.data.clone();
        let mut changed = false;
        for slot in &mut next.slots {
            if slot.running {
                slot.running = false;
                changed = true;
            }
        }
        if !changed {
            return Ok(());
        }
        self.persist(next)
    }

    // 先原子写盘，成功后再替换内存镜像。
    fn persist(&mut self, next: WallpaperSlotsFile) -> anyhow::Result<()> {
        write_json_atomic(&self.path, &next)?;
        self.data = next;
        Ok(())
    }
}

impl WallpaperSlotsStore {
    /// 直接把指定槽位的运行标记与目标清理为停止状态（内部用于失败回滚）。
    pub fn mark_stopped(&mut self, display_id: &str) -> anyhow::Result<()> {
        self.set_running(display_id, false)
    }
}
