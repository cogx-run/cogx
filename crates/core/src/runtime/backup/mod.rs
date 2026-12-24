//! 备份编排：插件源码与主题快照的列表、回退与过期清理。
//!
//! 备份目录统一按 `backups/<plugins|themes>/<目标标识>/<时间戳>_<版本>/` 存放；
//! 插件备份按工作区存放，主题备份同时覆盖工作区私有主题与全局主题。

use cogx_fs as fs;
use std::path::Path;

use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::runtime::state::CoreRuntime;

mod list;
mod restore;

impl CoreRuntime {
    // 按短 ID 读取已登记工作区记录；未登记返回 NOT_FOUND。
    pub(super) fn registered_workspace_record(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkspaceRecord> {
        let registry = self.workspace.registry();
        registry.record_or_not_found(workspace_id)
    }
}

// 判断路径是否为真实目录（不跟随符号链接）。
pub(super) fn is_real_directory(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(metadata) => metadata.is_dir(),
        Err(_) => false,
    }
}
