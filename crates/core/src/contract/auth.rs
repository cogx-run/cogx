use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct WorkspaceGrants {
    pub read: Vec<String>,
    pub write: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct AuthRecord {
    pub network: Vec<String>,
    pub workspace: WorkspaceGrants,
    pub quota_mb: u32,
}

/// 缺失或损坏时按“未授权 + 默认配额 1024 MB”处理。
impl Default for AuthRecord {
    fn default() -> Self {
        Self {
            network: Vec::new(),
            workspace: WorkspaceGrants::default(),
            quota_mb: 1024,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AuthRecord;
    use super::WorkspaceGrants;

    #[test]
    fn auth_record_default_is_unauthorized_with_default_quota() -> anyhow::Result<()> {
        let record: AuthRecord = serde_json::from_str("{}")?;
        assert_eq!(record, AuthRecord::default());
        assert!(record.network.is_empty());
        assert!(record.workspace.read.is_empty());
        assert!(record.workspace.write.is_empty());
        assert_eq!(record.quota_mb, 1024);

        let value = serde_json::to_value(&record)?;
        assert_eq!(
            value,
            serde_json::json!({
                "network": [],
                "workspace": { "read": [], "write": [] },
                "quota_mb": 1024
            })
        );
        Ok(())
    }

    #[test]
    fn auth_record_keeps_present_fields_and_defaults_rest() -> anyhow::Result<()> {
        let json = r#"{
            "network": ["api.github.com"],
            "workspace": { "read": ["notes"], "write": ["notes/out"] },
            "quota_mb": 2048
        }"#;
        let record: AuthRecord = serde_json::from_str(json)?;
        assert_eq!(record.network, vec!["api.github.com".to_string()]);
        assert_eq!(record.workspace.read, vec!["notes".to_string()]);
        assert_eq!(record.workspace.write, vec!["notes/out".to_string()]);
        assert_eq!(record.quota_mb, 2048);
        Ok(())
    }

    #[test]
    fn auth_record_round_trips() -> anyhow::Result<()> {
        let record = AuthRecord {
            network: vec!["api.github.com".to_string()],
            workspace: WorkspaceGrants {
                read: vec!["notes".to_string()],
                write: vec!["notes/out".to_string()],
            },
            quota_mb: 512,
        };
        let reparsed: AuthRecord = serde_json::from_str(&serde_json::to_string(&record)?)?;
        assert_eq!(reparsed, record);
        Ok(())
    }
}
