//! 工作区资源管理器与只读文件预览：列目录不隐藏点开头条目，读取内容按类型给出基础预览。
//!
//! 与插件文件服务不同：这里不做插件授权判定，只按工作区根做路径越界与符号链接防护。
//!
//! 模块按职责拆分：`list` 列目录，`create` 新建空文件，`preview` 路径边界与只读预览，`search` 文件名与内容搜索。

mod create;
mod list;
mod preview;
mod search;

pub use create::create_workspace_file;
pub use list::list_workspace_entries;
pub use preview::MAX_PREVIEW_FILE_BYTES;
pub use preview::MAX_PREVIEW_MEDIA_BYTES;
pub use preview::read_workspace_preview;
pub use preview::resolve_workspace_entry;
pub use preview::unsupported_workspace_preview;
pub use search::DEFAULT_SEARCH_LIMIT;
pub use search::MAX_SEARCH_LIMIT;
pub use search::search_workspace_files;

#[cfg(test)]
mod tests;
