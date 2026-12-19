//! JSON 落盘与数组文件加载辅助：统一 pretty + 换行格式与损坏容错口径。

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::contract::fallback::parse_array_report;
use crate::file::write_atomic;

/// 把 JSON 值序列化成带换行的 pretty 字节，供原子写与“缺失才写”场景复用。
pub fn json_pretty_bytes<T: Serialize>(value: &T) -> anyhow::Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// 按统一格式（pretty + 末尾换行）原子写回 JSON 文件。
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> anyhow::Result<()> {
    let bytes = json_pretty_bytes(value)?;
    write_atomic(path, &bytes)
}

/// 从磁盘加载 JSON 文件：缺失返回默认值且无警告；读取或解析失败回退默认值并返回警告。
///
/// 统一“缺失或损坏按默认值处理并记日志”的回退口径，供设置等对象/值文件复用。
pub fn load_json_or_default<T>(path: &Path, label: &str) -> (T, Option<String>)
where
    T: DeserializeOwned + Default,
{
    let raw = match fs::read_to_string(path) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return (T::default(), None),
        Err(error) => {
            return (
                T::default(),
                Some(format!(
                    "failed to read {label} {}: {error}",
                    path.display()
                )),
            );
        }
    };
    match serde_json::from_str::<T>(&raw) {
        Ok(value) => (value, None),
        Err(error) => (
            T::default(),
            Some(format!("{label} is corrupted {}: {error}", path.display())),
        ),
    }
}

/// 从磁盘加载 JSON 数组文件：缺失返回空列表，损坏回退空列表，单条无效只丢该条。
///
/// 返回值第二项是给上层记日志的警告文本；`label` 用于拼出与各业务一致的诊断描述。
pub fn load_json_array_file<T: DeserializeOwned>(
    path: &Path,
    label: &str,
) -> (Vec<T>, Option<String>) {
    let raw = match fs::read_to_string(path) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return (Vec::new(), None),
        Err(error) => {
            return (
                Vec::new(),
                Some(format!(
                    "failed to read {label} {}: {error}",
                    path.display()
                )),
            );
        }
    };
    let (items, dropped) = match parse_array_report::<T>(&raw) {
        Some(value) => value,
        None => {
            return (
                Vec::new(),
                Some(format!("{label} is corrupted: {}", path.display())),
            );
        }
    };
    let warning = if dropped > 0 {
        Some(format!(
            "dropped {dropped} invalid record(s) from {}",
            path.display()
        ))
    } else {
        None
    };
    (items, warning)
}

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::json_pretty_bytes;
    use super::load_json_array_file;
    use super::write_json_atomic;
    use crate::contract::PluginEntry;
    use crate::test_support::create_temp_root;
    use std::fs;

    // 覆盖：pretty 字节带末尾换行，原子写可读回等价 JSON。
    #[test]
    fn writes_pretty_json_with_trailing_newline() -> anyhow::Result<()> {
        let root = create_temp_root("file-json-write")?;
        let path = root.join("data.json");
        let value = serde_json::json!({ "name": "demo", "count": 2 });
        write_json_atomic(&path, &value)?;
        let raw = fs::read_to_string(&path)?;
        assert!(raw.ends_with('\n'));
        assert_eq!(serde_json::from_str::<serde_json::Value>(&raw)?, value);
        assert_eq!(json_pretty_bytes(&value)?, raw.as_bytes());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：数组文件缺失返回空且无警告，损坏与单条无效给出对应警告。
    #[test]
    fn loads_array_file_with_missing_corrupted_and_partial_cases() -> anyhow::Result<()> {
        let root = create_temp_root("file-json-load")?;
        let missing = root.join("missing.json");
        let (items, warning) = load_json_array_file::<PluginEntry>(&missing, "plugins file");
        assert!(items.is_empty());
        assert!(warning.is_none());

        let corrupted = root.join("corrupted.json");
        fs::write(&corrupted, "{not-an-array")?;
        let (items, warning) = load_json_array_file::<PluginEntry>(&corrupted, "plugins file");
        assert!(items.is_empty());
        assert!(
            warning
                .unwrap_or_default()
                .contains("plugins file is corrupted")
        );

        let partial = root.join("partial.json");
        fs::write(
            &partial,
            "[{\"source\":\"local\",\"plugin_name\":\"good\"},{\"source\":\"bad\"}]",
        )?;
        let (items, warning) = load_json_array_file::<PluginEntry>(&partial, "plugins file");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].plugin_name.as_str(), "good");
        assert!(warning.unwrap_or_default().contains("dropped 1 invalid"));
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
