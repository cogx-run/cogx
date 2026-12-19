use serde::de::DeserializeOwned;
use serde_json::Value;

/// 文件整体损坏或无法解析时回退到默认值，不猜、不修复。
pub fn parse_json_or_default<T>(raw: &str) -> T
where
    T: DeserializeOwned + Default,
{
    let Ok(value) = serde_json::from_str::<T>(raw) else {
        return T::default();
    };
    value
}

/// 解析 JSON 数组并返回保留项与丢弃条数；整体无法解析时返回 `None`。
pub fn parse_array_report<T>(raw: &str) -> Option<(Vec<T>, usize)>
where
    T: DeserializeOwned,
{
    let values = match serde_json::from_str::<Vec<Value>>(raw) {
        Ok(value) => value,
        Err(_) => return None,
    };
    let mut items = Vec::new();
    let mut dropped = 0usize;
    for value in values {
        match serde_json::from_value::<T>(value) {
            Ok(item) => items.push(item),
            Err(_) => dropped += 1,
        }
    }
    Some((items, dropped))
}

/// 数组文件整体损坏回退空数组；单条记录无效只丢该条。
pub fn parse_array_keep_valid<T>(raw: &str) -> Vec<T>
where
    T: DeserializeOwned,
{
    match parse_array_report::<T>(raw) {
        Some((items, _)) => items,
        None => Vec::new(),
    }
}

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::parse_array_keep_valid;
    use super::parse_array_report;
    use super::parse_json_or_default;
    use crate::contract::auth::AuthRecord;
    use crate::contract::plugin::PluginEntry;
    use crate::contract::workspace::WorkspaceRecord;

    // 覆盖：合法 JSON 正常解析，损坏或结构不符时回退默认值。
    #[test]
    fn parse_json_or_default_falls_back_on_corruption() -> anyhow::Result<()> {
        let valid = r#"{"quota_mb": 512}"#;
        let record = parse_json_or_default::<AuthRecord>(valid);
        assert_eq!(record.quota_mb, 512);

        let corrupted = parse_json_or_default::<AuthRecord>("{not json");
        assert_eq!(corrupted, AuthRecord::default());

        let wrong_shape = parse_json_or_default::<AuthRecord>("[]");
        assert_eq!(wrong_shape, AuthRecord::default());
        Ok(())
    }

    // 覆盖：数组逐条解析，保留有效项并统计丢弃条数；整体损坏返回 None。
    #[test]
    fn parse_array_report_keeps_valid_entries_and_counts_dropped() -> anyhow::Result<()> {
        let raw = r#"[
            { "source": "local", "plugin_name": "good" },
            { "source": "official", "plugin_name": "bad" },
            { "source": "local" }
        ]"#;
        let (entries, dropped) = match parse_array_report::<PluginEntry>(raw) {
            Some(value) => value,
            None => return Err(anyhow::anyhow!("expected parse result")),
        };
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].plugin_name.as_str(), "good");
        assert_eq!(dropped, 2);
        assert!(parse_array_report::<PluginEntry>("[oops").is_none());
        Ok(())
    }

    // 覆盖：只丢单条无效记录，其余有效记录保持原顺序。
    #[test]
    fn parse_array_keep_valid_drops_single_invalid_entries() -> anyhow::Result<()> {
        let raw = r#"[
            { "source": "local", "plugin_name": "good" },
            { "source": "official", "plugin_name": "bad" },
            { "source": "local" },
            { "source": "local", "plugin_name": "also-good", "enabled": true }
        ]"#;
        let entries = parse_array_keep_valid::<PluginEntry>(raw);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].plugin_name.as_str(), "good");
        assert_eq!(entries[1].plugin_name.as_str(), "also-good");
        assert!(entries[1].enabled);
        Ok(())
    }

    // 覆盖：文件整体不是数组或 JSON 损坏时返回空数组。
    #[test]
    fn parse_array_keep_valid_returns_empty_on_file_corruption() -> anyhow::Result<()> {
        let broken = parse_array_keep_valid::<WorkspaceRecord>("{\"workspace_id\":\"w-00\"}");
        assert!(broken.is_empty());
        let broken = parse_array_keep_valid::<WorkspaceRecord>("[oops");
        assert!(broken.is_empty());
        let mixed = parse_array_keep_valid::<WorkspaceRecord>(
            r#"[{"workspace_id":"w-00","name":"ok"},{"workspace_id":"bad"}]"#,
        );
        assert_eq!(mixed.len(), 1);
        assert_eq!(mixed[0].name, "ok");
        Ok(())
    }
}
