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
