// 工作区登记表（workspaces.json）的单元测试。

use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

mod manage;
mod register;

// 在临时根下创建指定名称的工作区目录。
fn create_workspace_dir(root: &Path, name: &str) -> anyhow::Result<PathBuf> {
    let dir = root.join(name);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

// 测试用全局登记表路径。
fn registry_path(root: &Path) -> PathBuf {
    root.join("global").join("workspaces.json")
}
