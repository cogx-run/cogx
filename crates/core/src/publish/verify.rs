//! 发布验证：按插件名校验清单条目与预期版本/sha256 是否一致。

use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkshopPublishVerifyResult;
use crate::source_manifest::SourceManifest;

/// 按插件名校验清单条目与预期版本/sha256 是否一致；返回字段级比对结果。
pub fn verify_manifest_entry(
    source_id: &SourceId,
    manifest: &SourceManifest,
    plugin_name: &PluginName,
    version: &str,
    sha256: &str,
    asset_reachable: bool,
) -> WorkshopPublishVerifyResult {
    let entry = manifest.find_plugin(plugin_name);
    let entry_found = entry.is_some();
    let entry_version = entry.map(|item| item.version.clone());
    let entry_sha256 = entry.map(|item| item.sha256.clone());
    WorkshopPublishVerifyResult {
        source_id: source_id.clone(),
        entry_found,
        version_matches: entry_version.as_deref() == Some(version),
        sha256_matches: entry_sha256.as_deref() == Some(sha256),
        asset_reachable,
        entry_version,
        entry_sha256,
    }
}

#[cfg(test)]
mod tests {
    use super::verify_manifest_entry;
    use crate::contract::PluginName;
    use crate::contract::SourceId;
    use crate::source_manifest::SourceManifest;
    use crate::source_manifest::SourceManifestEntry;

    // 覆盖：条目存在/缺失、版本与 sha256 匹配/失配的字段级比对。
    #[test]
    fn verifies_manifest_entry_fields() -> anyhow::Result<()> {
        let source_id = SourceId::parse("github-0123456789abcdef0123456789abcdef")?;
        let plugin_name = PluginName::parse("hello-cogx")?;
        let mut manifest = SourceManifest::new_initial("源", "", "", "2027-01-01T00:00:00Z");
        let entry = SourceManifestEntry {
            kind: "plugin".to_string(),
            id: plugin_name.clone(),
            title: "Hello".to_string(),
            description: String::new(),
            version: "1.0.0".to_string(),
            url: "https://example.com/hello-cogx-1.0.0.zip".to_string(),
            sha256: "a".repeat(64),
            keywords: Vec::new(),
            platforms: Vec::new(),
        };
        manifest.upsert_plugin(entry)?;

        let matched = verify_manifest_entry(
            &source_id,
            &manifest,
            &plugin_name,
            "1.0.0",
            &"a".repeat(64),
            true,
        );
        assert!(matched.entry_found);
        assert!(matched.version_matches);
        assert!(matched.sha256_matches);
        assert!(matched.asset_reachable);

        let mismatched = verify_manifest_entry(
            &source_id,
            &manifest,
            &plugin_name,
            "1.0.1",
            &"b".repeat(64),
            false,
        );
        assert!(mismatched.entry_found);
        assert!(!mismatched.version_matches);
        assert!(!mismatched.sha256_matches);
        assert!(!mismatched.asset_reachable);
        assert_eq!(mismatched.entry_version.as_deref(), Some("1.0.0"));
        assert_eq!(mismatched.entry_sha256, Some("a".repeat(64)));

        let other_name = PluginName::parse("other-cogx")?;
        let missing = verify_manifest_entry(
            &source_id,
            &manifest,
            &other_name,
            "1.0.0",
            &"a".repeat(64),
            true,
        );
        assert!(!missing.entry_found);
        assert!(!missing.version_matches);
        assert!(!missing.sha256_matches);

        Ok(())
    }
}
