//! 资产描述表：插件、主题与 UI 的目录名、备份根与标识规则集中在一处。
//!
//! 扫描器仍按各自格式解析内容，但目录布局、备份路径与标识校验统一从这里取，
//! 避免备份、回退、清理与残留扫描各自拼一套路径字符串。

use std::path::Path;
use std::path::PathBuf;

use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::error::CogxError;
use crate::theme::validate_theme_id;
use crate::workspace::COGX_DIR_NAME;

/// 受管资产类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssetKind {
    /// 插件。
    Plugin,
    /// 主题。
    Theme,
    /// UI。
    Ui,
}

impl AssetKind {
    /// 全部资产类别，供测试与遍历使用。
    pub const ALL: [AssetKind; 3] = [Self::Plugin, Self::Theme, Self::Ui];

    /// 工作区 `.cogx/` 与全局根下的内容目录名。
    pub fn content_dir(self) -> &'static str {
        match self {
            Self::Plugin => "plugins",
            Self::Theme => "themes",
            Self::Ui => "ui",
        }
    }

    /// `backups/` 下的类别目录名。
    pub fn backup_dir(self) -> &'static str {
        match self {
            Self::Plugin => "plugins",
            Self::Theme => "themes",
            Self::Ui => "ui",
        }
    }

    /// 是否允许工作区私有副本。
    pub fn supports_workspace(self) -> bool {
        matches!(self, Self::Plugin | Self::Theme)
    }

    /// 校验资产标识文本：插件为 `<source>.<plugin-name>`，主题与 UI 同形。
    pub fn validate_id(self, id: &str) -> anyhow::Result<()> {
        match self {
            Self::Plugin => {
                PluginId::parse(id)?;
                Ok(())
            }
            Self::Theme => validate_theme_id(id),
            Self::Ui => validate_ui_id(id),
        }
    }

    /// 工作区侧内容根目录 `<workspace>/.cogx/<content_dir>`。
    pub fn workspace_content_root(self, workspace_root: &Path) -> PathBuf {
        workspace_root.join(COGX_DIR_NAME).join(self.content_dir())
    }

    /// 工作区侧备份根目录 `<workspace>/.cogx/backups/<backup_dir>`。
    pub fn workspace_backup_root(self, workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(COGX_DIR_NAME)
            .join("backups")
            .join(self.backup_dir())
    }

    /// 全局侧内容根目录 `<global>/<content_dir>`。
    pub fn global_content_root(self, global_root: &Path) -> PathBuf {
        global_root.join(self.content_dir())
    }

    /// 全局侧备份根目录 `<global>/backups/<backup_dir>`。
    pub fn global_backup_root(self, global_root: &Path) -> PathBuf {
        global_root.join("backups").join(self.backup_dir())
    }

    /// 工作区侧某个目标的备份目录 `<workspace>/.cogx/backups/<backup_dir>/<target_id>`。
    pub fn workspace_target_backup_root(self, workspace_root: &Path, target_id: &str) -> PathBuf {
        self.workspace_backup_root(workspace_root).join(target_id)
    }

    /// 全局侧某个目标的备份目录 `<global>/backups/<backup_dir>/<target_id>`。
    pub fn global_target_backup_root(self, global_root: &Path, target_id: &str) -> PathBuf {
        self.global_backup_root(global_root).join(target_id)
    }
}

// 校验 UI 标识：与主题同形 `<source>.<ui-name>`，名称段不含点号。
fn validate_ui_id(id: &str) -> anyhow::Result<()> {
    let (source_text, ui_name_text) = id
        .split_once('.')
        .ok_or_else(|| CogxError::invalid_argument("ui id must be <source>.<ui-name>"))?;
    if ui_name_text.contains('.') {
        return Err(CogxError::invalid_argument("ui id must be <source>.<ui-name>").into());
    }
    SourceId::parse(source_text)?;
    PluginName::parse(ui_name_text)?;
    Ok(())
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::AssetKind;
    use std::path::Path;

    // 覆盖：三类资产的目录名与工作区支持范围符合目录布局约定。
    #[test]
    fn asset_kinds_map_to_expected_directories() {
        assert_eq!(AssetKind::Plugin.content_dir(), "plugins");
        assert_eq!(AssetKind::Theme.content_dir(), "themes");
        assert_eq!(AssetKind::Ui.content_dir(), "ui");
        assert_eq!(AssetKind::Plugin.backup_dir(), "plugins");
        assert_eq!(AssetKind::Theme.backup_dir(), "themes");
        assert_eq!(AssetKind::Ui.backup_dir(), "ui");
        assert!(AssetKind::Plugin.supports_workspace());
        assert!(AssetKind::Theme.supports_workspace());
        assert!(!AssetKind::Ui.supports_workspace());
    }

    // 覆盖：工作区与全局的备份路径按资产类别和标识拼出，不含多余层级。
    #[test]
    fn backup_roots_follow_asset_layout() {
        let workspace = Path::new("/tmp/ws");
        let global = Path::new("/tmp/global");
        assert_eq!(
            AssetKind::Plugin.workspace_target_backup_root(workspace, "local.demo"),
            workspace.join(".cogx/backups/plugins/local.demo")
        );
        assert_eq!(
            AssetKind::Theme.workspace_target_backup_root(workspace, "local.dark"),
            workspace.join(".cogx/backups/themes/local.dark")
        );
        assert_eq!(
            AssetKind::Theme.global_target_backup_root(global, "local.dark"),
            global.join("backups/themes/local.dark")
        );
        assert_eq!(
            AssetKind::Ui.global_backup_root(global),
            global.join("backups/ui")
        );
    }

    // 覆盖：标识校验按类别分别执行，非法标识被拒绝。
    #[test]
    fn validates_asset_ids_by_kind() {
        assert!(AssetKind::Plugin.validate_id("local.demo").is_ok());
        assert!(AssetKind::Plugin.validate_id("demo").is_err());
        assert!(AssetKind::Theme.validate_id("local.dark").is_ok());
        assert!(AssetKind::Theme.validate_id("dark").is_err());
        assert!(AssetKind::Ui.validate_id("built-in.origin").is_ok());
        assert!(AssetKind::Ui.validate_id("a.b.c").is_err());
    }
}
