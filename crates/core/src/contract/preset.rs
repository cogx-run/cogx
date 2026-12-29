// 分屏预设契约：预设短 ID、布局、槽位、保存输入与视图。

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::identifiers::{PluginId, PluginMode};

const BASE36_ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

fn is_base36(byte: u8) -> bool {
    byte.is_ascii_digit() || byte.is_ascii_lowercase()
}

/// 分屏预设短 ID：`p-` 加两位小写 base36，规则与工作区短 ID 相同。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct PresetId(String);

impl PresetId {
    /// 预设短 ID 固定前缀。
    pub const PREFIX: &str = "p-";
    /// 预设短 ID 总长度：前缀加两位 base36。
    pub const LENGTH: usize = 4;
    /// 可用预设短 ID 总数：36 × 36。
    pub const POOL_SIZE: usize = 36 * 36;

    /// 校验固定前缀与两位 base36 后缀。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        let bytes = value.as_bytes();
        if bytes.len() != Self::LENGTH {
            return Err(crate::error::CogxError::invalid_argument(format!(
                "preset id must be {} characters, got {}",
                Self::LENGTH,
                bytes.len()
            ))
            .into());
        }
        if bytes[0] != b'p' || bytes[1] != b'-' {
            return Err(
                crate::error::CogxError::invalid_argument("preset id must start with p-").into(),
            );
        }
        if !is_base36(bytes[2]) || !is_base36(bytes[3]) {
            return Err(crate::error::CogxError::invalid_argument(
                "preset id suffix must be two lowercase base36 characters",
            )
            .into());
        }
        Ok(Self(value.to_string()))
    }

    /// 从 `p-00` 起按 base36 顺序找最小可用值；池满直接报错，不扩位。
    pub fn allocate(used: &[PresetId]) -> anyhow::Result<Self> {
        for index in 0..Self::POOL_SIZE {
            let candidate = Self::from_index(index)?;
            let mut occupied = false;
            for item in used {
                if item == &candidate {
                    occupied = true;
                    break;
                }
            }
            if !occupied {
                return Ok(candidate);
            }
        }
        Err(crate::error::CogxError::new(
            crate::contract::ErrorCode::TooMany,
            "preset id pool exhausted",
        )
        .into())
    }

    fn from_index(index: usize) -> anyhow::Result<Self> {
        if index >= Self::POOL_SIZE {
            return Err(crate::error::CogxError::invalid_argument(format!(
                "preset id index out of range: {index}"
            ))
            .into());
        }
        let high = BASE36_ALPHABET[index / 36] as char;
        let low = BASE36_ALPHABET[index % 36] as char;
        let value = format!("p-{high}{low}");
        Self::parse(&value)
    }

    /// 返回预设短 ID 的原始字符串。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PresetId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for PresetId {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for PresetId {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<PresetId> for String {
    fn from(value: PresetId) -> Self {
        value.0
    }
}

/// 分屏预设布局：2 / 3 / 4 槽的固定均分排布。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PresetLayout {
    /// 左右两列各半。
    #[default]
    Two,
    /// 左侧一列占满，右侧上下各半。
    Three,
    /// 2×2 十字均分。
    Four,
}

impl PresetLayout {
    /// 该布局固定的普通槽数量。
    pub fn slot_count(self) -> usize {
        match self {
            Self::Two => 2,
            Self::Three => 3,
            Self::Four => 4,
        }
    }
}

/// `presets.json` 中保存的一条分屏预设。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Preset {
    /// `p-` 加两位 base36 的预设短 ID。
    pub preset_id: PresetId,
    /// 用户自定义的预设显示名。
    #[serde(default)]
    pub name: String,
    /// 打开方式：dock 嵌主窗 / solo 独立预设窗。
    #[serde(default)]
    pub mode: PluginMode,
    /// 普通槽布局：2 / 3 / 4 固定均分。
    #[serde(default)]
    pub layout: PresetLayout,
    /// 普通槽：长度等于布局槽位数，空槽为 `null`。
    #[serde(default)]
    pub panel_slots: Vec<Option<PluginId>>,
    /// Solo 槽：数量不限，按数组顺序唤起。
    #[serde(default)]
    pub solo_slots: Vec<PluginId>,
}

/// 预设当前运行承载位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PresetPlace {
    /// 寄生于工作区主窗内。
    Embedded,
    /// 独立分屏预设窗。
    Window,
    /// 铺在显示器桌面层的壁纸窗口。
    Wallpaper,
}

/// 宿主前端看到的分屏预设视图：配置加运行状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PresetView {
    /// 预设短 ID。
    pub preset_id: PresetId,
    /// 用户自定义的预设显示名。
    pub name: String,
    /// 打开方式：dock 嵌主窗 / solo 独立预设窗。
    pub mode: PluginMode,
    /// 普通槽布局：2 / 3 / 4 固定均分。
    pub layout: PresetLayout,
    /// 普通槽插件列表，空槽为 `null`。
    pub panel_slots: Vec<Option<PluginId>>,
    /// Solo 槽插件列表。
    pub solo_slots: Vec<PluginId>,
    /// 当前是否已打开。
    pub running: bool,
    /// 当前运行位置；未打开为空。
    pub running_place: Option<PresetPlace>,
}

/// `preset.set` 入参：`preset_id` 为空表示新建。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PresetInput {
    /// 已有预设短 ID；为空表示新建。
    #[serde(default)]
    pub preset_id: Option<PresetId>,
    /// 预设显示名。
    #[serde(default)]
    pub name: String,
    /// 打开方式：dock 嵌主窗 / solo 独立预设窗。
    #[serde(default)]
    pub mode: PluginMode,
    /// 普通槽布局：2 / 3 / 4 固定均分。
    #[serde(default)]
    pub layout: PresetLayout,
    /// 普通槽插件列表，空槽为 `null`。
    #[serde(default)]
    pub panel_slots: Vec<Option<PluginId>>,
    /// Solo 槽插件列表。
    #[serde(default)]
    pub solo_slots: Vec<PluginId>,
}
