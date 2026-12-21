// 权限与 workspace API 集成测试：覆盖授权表、目录范围判定、即时撤回、软删回收站、配额与审计日志。

#[path = "../common/mod.rs"]
mod common;

use std::fs;

mod management;
mod permissions;

// 在工作区根写入测试文件（自动创建父目录）。
fn write_workspace_file(
    workspace: &std::path::Path,
    relative: &str,
    content: &[u8],
) -> anyhow::Result<()> {
    let mut target = workspace.to_path_buf();
    for segment in relative.split('/') {
        target.push(segment);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, content)?;
    Ok(())
}
