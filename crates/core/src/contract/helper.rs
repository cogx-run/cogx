//! AI 助手文档与提示词合并契约。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

/// 单份内置文档：文件名与原始 Markdown 内容。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HelperDocView {
    /// 文件名，同时作为文档一级标题。
    pub file_name: String,
    /// Markdown 原文。
    pub content: String,
}

/// `helper.docs` 返回：四份内置文档原文。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HelperDocsResult {
    /// 文档列表，顺序为 helper.md、cogx.md、plugin-api.md、theme.md。
    pub docs: Vec<HelperDocView>,
}

/// `helper.copy_prompt` 返回：写入剪贴板的合并提示词统计。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HelperCopyResult {
    /// 写入剪贴板的字符总数。
    pub chars: usize,
    /// 合并的文档份数。
    pub doc_count: usize,
}

/// `helper.download_types` 返回：类型声明的保存位置与字节数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HelperDownloadResult {
    /// 保存到系统下载目录后的完整路径。
    pub path: String,
    /// 写入文件的字节数。
    pub bytes: u64,
}
