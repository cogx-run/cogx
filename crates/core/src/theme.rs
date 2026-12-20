//! 固定色板与文字/工作区主题色哈希：与前端 `ui/icon.ts` 保持同一算法与色板。

use crate::contract::WorkspaceId;

/// 预设文字图标底色与工作区主题色共用的色板。
pub const TEXT_ICON_COLORS: [&str; 8] = [
    "#0ea5e9", "#6366f1", "#10b981", "#f59e0b", "#ec4899", "#8b5cf6", "#14b8a6", "#ef4444",
];

/// 按文本做稳定哈希（JS 侧 `hash * 31 + codePoint >>> 0`），返回固定色板中的颜色。
pub fn hash_text_icon_color(text: &str) -> &'static str {
    let mut hash: u32 = 0;
    for character in text.chars() {
        hash = hash.wrapping_mul(31).wrapping_add(character as u32);
    }
    let index = (hash as usize) % TEXT_ICON_COLORS.len();
    TEXT_ICON_COLORS[index]
}

/// 工作区主题色：按短 ID 哈希映射到固定色板，与插件缺图标时的文字图标规则一致。
pub fn workspace_theme_color(workspace_id: &WorkspaceId) -> &'static str {
    hash_text_icon_color(workspace_id.as_str())
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::hash_text_icon_color;
    use super::workspace_theme_color;
    use crate::contract::WorkspaceId;

    // 覆盖：同一文本颜色稳定；所有结果都落在预设色板内。
    #[test]
    fn hashes_text_color_deterministically() {
        assert_eq!(
            hash_text_icon_color("pomodoro"),
            hash_text_icon_color("pomodoro")
        );
        for text in ["a", "番茄钟", "w-00", "w-0z", ""] {
            assert!(super::TEXT_ICON_COLORS.contains(&hash_text_icon_color(text)));
        }
    }

    // 覆盖：工作区主题色按短 ID 稳定映射，不依赖名称与路径。
    #[test]
    fn derives_workspace_theme_color_from_short_id() -> anyhow::Result<()> {
        let id = WorkspaceId::parse("w-00")?;
        assert_eq!(workspace_theme_color(&id), hash_text_icon_color("w-00"));
        assert_eq!(workspace_theme_color(&id), workspace_theme_color(&id));
        assert!(super::TEXT_ICON_COLORS.contains(&workspace_theme_color(&id)));
        Ok(())
    }
}
