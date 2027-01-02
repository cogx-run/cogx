use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::CogxError;

mod developer_id;
mod event_name;
mod plugin_id;
mod plugin_name;
mod reserved;
mod source_id;
mod workspace_id;

pub use developer_id::DeveloperId;
pub use event_name::EventName;
pub use plugin_id::PluginId;
pub use plugin_id::PluginNamespace;
pub use plugin_name::PluginName;
pub use reserved::RESERVED_KEYWORDS;
pub use reserved::is_reserved_keyword;
pub use source_id::SourceId;
pub use workspace_id::WorkspaceId;

// 构造统一的参数错误，减少各解析函数的重复写法。
fn invalid(message: impl Into<String>) -> anyhow::Error {
    CogxError::invalid_argument(message).into()
}

fn is_lower_alnum(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

/// RFC 1123 子集标签校验：1–60 个字符，只含小写字母、数字和连字符，首尾必须是字母或数字。
///
/// 插件名、来源模式与事件目标前缀共用这同一套规则，避免各处重复实现。
pub fn is_valid_label(value: &str) -> bool {
    if value.is_empty() || value.len() > PluginName::MAX_LEN {
        return false;
    }
    let bytes = value.as_bytes();
    let first = bytes[0];
    let last = bytes[bytes.len() - 1];
    if !is_lower_alnum(first) || !is_lower_alnum(last) {
        return false;
    }
    for byte in bytes {
        if !is_lower_alnum(*byte) && *byte != b'-' {
            return false;
        }
    }
    true
}

/// 插件运行形态：停靠 Dock、独立 Solo 窗口或显示器壁纸模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PluginMode {
    #[default]
    Dock,
    Solo,
    Wallpaper,
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
