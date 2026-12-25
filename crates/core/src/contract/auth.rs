use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 工作区目录授权：`read` 与 `write` 均存放相对目录列表。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct WorkspaceGrants {
    /// 允许只读的目录。
    pub read: Vec<String>,
    /// 允许读写的目录。
    pub write: Vec<String>,
}

/// CSP 放宽项授权状态：当前只有是否允许外部静态资源。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct CspGrants {
    /// 是否允许加载外部样式、图片、媒体与字体。
    #[serde(rename = "static")]
    #[ts(rename = "static")]
    pub static_assets: bool,
}

/// 插件权限落盘记录：网络白名单、工作区授权、CSP 放宽项与存储配额。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct AuthRecord {
    /// 允许访问的网络主机名（可带端口）。
    pub network: Vec<String>,
    /// 工作区目录读写授权。
    pub workspace: WorkspaceGrants,
    /// CSP 放宽项授权状态。
    pub csp: CspGrants,
    /// 插件存储配额，单位 MB。
    pub quota_mb: u32,
}

/// 缺失或损坏时按“未授权 + 默认配额 1024 MB”处理。
impl Default for AuthRecord {
    fn default() -> Self {
        Self {
            network: Vec::new(),
            workspace: WorkspaceGrants::default(),
            csp: CspGrants::default(),
            quota_mb: 1024,
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::AuthRecord;
    use super::CspGrants;
    use super::WorkspaceGrants;

    // 覆盖：缺字段反序列化时全部落默认值，默认未授权且配额 1024 MB。
    #[test]
    fn auth_record_default_is_unauthorized_with_default_quota() -> anyhow::Result<()> {
        let record: AuthRecord = serde_json::from_str("{}")?;
        assert_eq!(record, AuthRecord::default());
        assert!(record.network.is_empty());
        assert!(record.workspace.read.is_empty());
        assert!(record.workspace.write.is_empty());
        assert!(!record.csp.static_assets);
        assert_eq!(record.quota_mb, 1024);

        let value = serde_json::to_value(&record)?;
        assert_eq!(
            value,
            serde_json::json!({
                "network": [],
                "workspace": { "read": [], "write": [] },
                "csp": { "static": false },
                "quota_mb": 1024
            })
        );
        Ok(())
    }

    // 覆盖：已提供的字段保留原值，仅缺失字段回落默认。
    #[test]
    fn auth_record_keeps_present_fields_and_defaults_rest() -> anyhow::Result<()> {
        let json = r#"{
            "network": ["api.github.com", "127.0.0.1:8080"],
            "workspace": { "read": ["notes"], "write": ["notes/out"] },
            "csp": { "static": true },
            "quota_mb": 2048
        }"#;
        let record: AuthRecord = serde_json::from_str(json)?;
        assert_eq!(
            record.network,
            vec!["api.github.com".to_string(), "127.0.0.1:8080".to_string()]
        );
        assert_eq!(record.workspace.read, vec!["notes".to_string()]);
        assert_eq!(record.workspace.write, vec!["notes/out".to_string()]);
        assert!(record.csp.static_assets);
        assert_eq!(record.quota_mb, 2048);
        Ok(())
    }

    // 覆盖：完整记录 JSON 往返后内容一致。
    #[test]
    fn auth_record_round_trips() -> anyhow::Result<()> {
        let record = AuthRecord {
            network: vec!["api.github.com".to_string(), "127.0.0.1:8080".to_string()],
            workspace: WorkspaceGrants {
                read: vec!["notes".to_string()],
                write: vec!["notes/out".to_string()],
            },
            csp: CspGrants {
                static_assets: true,
            },
            quota_mb: 512,
        };
        let reparsed: AuthRecord = serde_json::from_str(&serde_json::to_string(&record)?)?;
        assert_eq!(reparsed, record);
        Ok(())
    }
}
