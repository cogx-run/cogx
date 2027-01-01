//! 插件导入共享数据类型：进度回调、导入结果、准备结果与单 HTML 二次命名覆写。

use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::SourceId;

use super::scan::ImportCandidate;
use super::session::UploadSessionMeta;

/// 导入进度阶段：解压按字节推进，目录复制按文件数推进，导入按候选资源数推进。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportProgressPhase {
    Copying,
    Extracting,
    Importing,
}

impl ImportProgressPhase {
    /// 推送帧里使用的稳定阶段文本。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Copying => "copying",
            Self::Extracting => "extracting",
            Self::Importing => "importing",
        }
    }
}

/// 一次进度回调：当前完成量与总量。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportProgress {
    /// 当前所处阶段。
    pub phase: ImportProgressPhase,
    /// 已完成量：解压按字节计，导入按候选资源个数计。
    pub current: u64,
    /// 总量：解压按预估未压缩字节计，导入按候选资源个数计。
    pub total: u64,
}

/// 单个导入成功插件的映射：保留扫描出的原名与最终落盘名字。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedPlugin {
    /// 扫描出的原始名字（目录名、包名、文件名或标题）。
    pub original_name: String,
    /// 插件来源；导入固定为 `local`。
    pub source: SourceId,
    /// 最终落盘的插件名。
    pub plugin_name: PluginName,
}

impl ImportedPlugin {
    /// 拼出插件标识 `local.<plugin_name>`。
    pub fn plugin_id(&self) -> PluginId {
        PluginId::from_parts(&self.source, &self.plugin_name)
    }
}

/// 单个导入成功主题的映射：保留扫描出的原名与最终落盘名字。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedTheme {
    /// 扫描出的原始名字（目录名）。
    pub original_name: String,
    /// 主题来源；导入固定为 `local`。
    pub source: SourceId,
    /// 最终落盘的主题名。
    pub theme_name: PluginName,
}

impl ImportedTheme {
    /// 拼出主题标识 `local.<theme_name>`。
    pub fn theme_id(&self) -> String {
        format!("{}.{}", self.source.as_str(), self.theme_name.as_str())
    }
}

/// 一次暂存会话导入的资源汇总：插件与主题分别记录，来自同一批候选。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportedResources {
    /// 成功导入的插件。
    pub plugins: Vec<ImportedPlugin>,
    /// 成功导入的主题。
    pub themes: Vec<ImportedTheme>,
}

/// 准备阶段结果：更新后的会话记录与扫描出的候选资源。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedStaging {
    /// 用于预览的候选插件与主题列表；空表示暂存内容里没有可用入口。
    pub candidates: Vec<ImportCandidate>,
    /// 更新后的会话记录。
    pub meta: UploadSessionMeta,
}

/// 单 HTML 导入的二次命名覆写：用户敲定最终落盘目录名与写回 HTML 的标题。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportRename {
    /// 最终插件目录名；由 Rust 清洗、校验与重名追号。
    pub plugin_name: Option<String>,
    /// 写回 HTML 元数据的最终标题。
    pub title: Option<String>,
}
