// 单元测试共享辅助：临时目录创建与错误码提取。

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use crate::contract::ErrorCode;
use crate::error::CogxError;

// 同一进程内并发测试的临时目录序号。
static TEMP_ROOT_COUNTER: AtomicU64 = AtomicU64::new(0);

/// 测试用临时目录：按标签、进程号、时间与自增序号保证唯一。
pub(crate) fn create_temp_root(tag: &str) -> anyhow::Result<PathBuf> {
    let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_nanos(),
        Err(_) => 0,
    };
    let counter = TEMP_ROOT_COUNTER.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!(
        "cogx-{tag}-{}-{nanos}-{counter}",
        std::process::id()
    ));
    fs::create_dir_all(&root)?;
    Ok(root)
}

/// 取出错误链上的标准错误码，供单测断言使用。
pub(crate) fn error_code(error: &anyhow::Error) -> Option<ErrorCode> {
    error.downcast_ref::<CogxError>().map(|value| value.code)
}
