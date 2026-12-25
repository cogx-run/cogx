// 源码导入集成测试：覆盖 HTTP 流式上传、暂存会话记录、解压准备、批量导入、剪贴板与失败日志。

#[path = "../common/mod.rs"]
mod common;

use common::TempEnv;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

mod batch;
mod directory;
mod path;
mod theme;
mod upload;

// 在系统日志里查找指定事件与结果是否出现。
fn has_log(records: &[Value], event: &str, result: &str) -> bool {
    let mut found = false;
    for record in records {
        if record["event"] == event && record["result"] == result {
            found = true;
            break;
        }
    }
    found
}

// 读取上传缓存区里唯一会话的 meta.json。
fn read_only_session_meta(env: &TempEnv) -> anyhow::Result<(PathBuf, Value)> {
    let import_root = env.import_root();
    let entries = fs::read_dir(&import_root)?;
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let meta_path = entry.path().join("meta.json");
        if !meta_path.is_file() {
            continue;
        }
        let meta: Value = serde_json::from_str(&fs::read_to_string(&meta_path)?)?;
        return Ok((meta_path, meta));
    }
    Err(anyhow::anyhow!("no import session meta found"))
}
