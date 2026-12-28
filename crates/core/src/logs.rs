//! 全局日志线路：三路 JSONL（根审计/系统、startup、usage）的写入、读取、筛选、导出与清理。
//!
//! 写入由独立写线程完成（`writer` 子模块），读、导出与清理按日分卷、时间倒序处理。

mod reader;
mod redact;
mod writer;

pub use reader::LogFilterOptions;
pub use reader::cleanup_logs;
pub use reader::collect_filter_options;
pub use reader::export_entries;
pub use reader::latest_startup_phases;
pub use reader::read_entries;
pub(crate) use redact::sanitize_json_strings;
pub use redact::sanitize_log_text;
pub use writer::JsonlLogger;
pub use writer::flush_root;

use crate::contract::LogCleanupParams;
use crate::contract::LogExportParams;
use crate::contract::LogListParams;
use crate::error::CogxError;

/// 启动耗时子目录名。
pub const LOG_DIR_STARTUP: &str = "startup";
/// 占用快照子目录名。
pub const LOG_DIR_USAGE: &str = "usage";
/// 导出文件子目录名；不参与日志扫描与清理。
pub const LOG_DIR_EXPORTS: &str = "exports";

/// 日志类型：系统/审计、启动耗时、占用快照。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    System,
    Startup,
    Usage,
}

impl LogKind {
    /// 解析日志类型文本；未知值返回参数错误。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        match value {
            "system" => Ok(Self::System),
            "startup" => Ok(Self::Startup),
            "usage" => Ok(Self::Usage),
            other => {
                Err(CogxError::invalid_argument(format!("unsupported log type: {other}")).into())
            }
        }
    }

    /// 稳定文本名，同时作为日志记录 `type` 字段。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Startup => "startup",
            Self::Usage => "usage",
        }
    }

    // 日志目录相对根目录的路径；系统日志直接位于根目录。
    fn relative_dir(&self) -> &'static str {
        match self {
            Self::System => "",
            Self::Startup => LOG_DIR_STARTUP,
            Self::Usage => LOG_DIR_USAGE,
        }
    }
}

/// 日志查询与导出的筛选条件。
#[derive(Debug, Clone, Default)]
pub struct LogFilter {
    /// 日志类型；为空表示三路一起查。
    pub log_type: Option<LogKind>,
    /// 级别集合（小写比较）；为空表示不过滤级别。
    pub levels: Vec<String>,
    /// 只保留指定工作区；为空表示不过滤。
    pub workspace_id: Option<String>,
    /// 只保留指定插件；为空表示不过滤。
    pub plugin_id: Option<String>,
    /// 只保留指定日志分区（core / window / web / plugin）。
    pub partition: Option<String>,
    /// 只保留指定插件来源标识。
    pub source: Option<String>,
    /// 插件名字模糊搜索（匹配插件标识与消息文本）。
    pub plugin_search: Option<String>,
    /// 起始日期（YYYY-MM-DD）。
    pub from_date: Option<String>,
    /// 结束日期（YYYY-MM-DD）。
    pub to_date: Option<String>,
}

impl LogFilter {
    /// 由原始筛选输入构造统一筛选条件；空串视为不过滤，级别统一转小写，类型支持空串与 `all`。
    pub fn from_input(input: LogFilterInput) -> anyhow::Result<Self> {
        let log_type = parse_log_kind(input.log_type.as_deref())?;
        let mut normalized_levels: Vec<String> = Vec::new();
        for level in &input.levels {
            let trimmed = level.trim();
            if trimmed.is_empty() {
                continue;
            }
            normalized_levels.push(trimmed.to_ascii_lowercase());
        }
        Ok(Self {
            log_type,
            levels: normalized_levels,
            workspace_id: normalize_filter_text(input.workspace_id.as_deref()),
            plugin_id: normalize_filter_text(input.plugin_id.as_deref()),
            partition: normalize_filter_text(input.partition.as_deref()),
            source: normalize_filter_text(input.source.as_deref()),
            plugin_search: normalize_filter_text(input.plugin_search.as_deref()),
            from_date: normalize_filter_text(input.from_date.as_deref()),
            to_date: normalize_filter_text(input.to_date.as_deref()),
        })
    }
}

/// 日志筛选原始输入：查询、导出与清理共用同一套字段，再统一归一化为 `LogFilter`。
#[derive(Debug, Clone, Default)]
pub struct LogFilterInput {
    /// 日志类型文本；空串与 `all` 视为全部。
    pub log_type: Option<String>,
    /// 级别集合（大小写不敏感）。
    pub levels: Vec<String>,
    /// 关联工作区短 ID。
    pub workspace_id: Option<String>,
    /// 关联插件标识。
    pub plugin_id: Option<String>,
    /// 日志分区。
    pub partition: Option<String>,
    /// 插件来源标识。
    pub source: Option<String>,
    /// 插件名字模糊搜索。
    pub plugin_search: Option<String>,
    /// 起始日期（YYYY-MM-DD）。
    pub from_date: Option<String>,
    /// 结束日期（YYYY-MM-DD）。
    pub to_date: Option<String>,
}

impl From<&LogListParams> for LogFilterInput {
    fn from(value: &LogListParams) -> Self {
        Self {
            log_type: value.log_type.clone(),
            levels: value.levels.clone(),
            workspace_id: value.workspace_id.clone(),
            plugin_id: value.plugin_id.clone(),
            partition: value.partition.clone(),
            source: value.source.clone(),
            plugin_search: value.plugin_search.clone(),
            from_date: value.from_date.clone(),
            to_date: value.to_date.clone(),
        }
    }
}

impl From<&LogExportParams> for LogFilterInput {
    fn from(value: &LogExportParams) -> Self {
        Self {
            log_type: value.log_type.clone(),
            levels: value.levels.clone(),
            workspace_id: value.workspace_id.clone(),
            plugin_id: value.plugin_id.clone(),
            partition: value.partition.clone(),
            source: value.source.clone(),
            plugin_search: value.plugin_search.clone(),
            from_date: value.from_date.clone(),
            to_date: value.to_date.clone(),
        }
    }
}

impl From<&LogCleanupParams> for LogFilterInput {
    fn from(value: &LogCleanupParams) -> Self {
        Self {
            log_type: value.log_type.clone(),
            levels: value.levels.clone(),
            workspace_id: value.workspace_id.clone(),
            plugin_id: value.plugin_id.clone(),
            partition: value.partition.clone(),
            source: value.source.clone(),
            plugin_search: value.plugin_search.clone(),
            from_date: value.from_date.clone(),
            to_date: value.to_date.clone(),
        }
    }
}

// 把可选字符串字段规范化：空串视为不过滤。
fn normalize_filter_text(value: Option<&str>) -> Option<String> {
    let text = value?;
    if text.is_empty() {
        return None;
    }
    Some(text.to_string())
}

// 把可选日志类型文本解析成枚举；空串与 `all` 视为全部类型。
fn parse_log_kind(value: Option<&str>) -> anyhow::Result<Option<LogKind>> {
    let Some(text) = value else {
        return Ok(None);
    };
    if text.is_empty() || text == "all" {
        return Ok(None);
    }
    let kind = LogKind::parse(text)?;
    Ok(Some(kind))
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
