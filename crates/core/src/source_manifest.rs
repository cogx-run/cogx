//! `cogx-source.json` 清单模型：解析、校验、生成与按 `(type, id)` 合并。
//!
//! 清单是工坊源的内容目录：`schema_version` 固定为 1，条目按类型与插件名唯一。

use serde::Deserialize;
use serde::Serialize;
use url::Url;

use crate::contract::PluginName;
use crate::error::CogxError;

/// 当前支持的清单版本。
pub const SOURCE_MANIFEST_SCHEMA_VERSION: u32 = 1;
/// 支持的内容类型：插件、主题、UI。
pub const SUPPORTED_TYPES: [&str; 3] = ["plugin", "theme", "ui"];

/// `cogx-source.json` 顶层结构。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceManifest {
    /// 清单格式版本，固定为 1。
    pub schema_version: u32,
    /// 源展示名称。
    #[serde(default)]
    pub title: String,
    /// 源简介。
    #[serde(default)]
    pub description: String,
    /// 源作者。
    #[serde(default)]
    pub author: String,
    /// 主页；可选。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// 最近更新时间（ISO 8601 UTC）；可选。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    /// 内容条目列表。
    #[serde(default)]
    pub list: Vec<SourceManifestEntry>,
}

/// `cogx-source.json` 中的单个内容条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceManifestEntry {
    /// 内容类型：`plugin` / `theme` / `ui`。
    #[serde(rename = "type")]
    pub kind: String,
    /// 内容名（不含命名空间）。
    pub id: PluginName,
    /// 展示标题。
    #[serde(default)]
    pub title: String,
    /// 一句话简介。
    #[serde(default)]
    pub description: String,
    /// 语义化版本。
    pub version: String,
    /// 包下载地址：https 绝对地址或相对清单的路径。
    pub url: String,
    /// 包文件 sha256（64 位小写十六进制）。
    #[serde(default)]
    pub sha256: String,
    /// 关键词。
    #[serde(default)]
    pub keywords: Vec<String>,
    /// 支持平台；空数组表示全平台。
    #[serde(default)]
    pub platforms: Vec<String>,
}

impl SourceManifest {
    /// 生成一份初始空清单。
    pub fn new_initial(title: &str, description: &str, author: &str, updated_at: &str) -> Self {
        Self {
            schema_version: SOURCE_MANIFEST_SCHEMA_VERSION,
            title: title.trim().to_string(),
            description: description.trim().to_string(),
            author: author.trim().to_string(),
            homepage: None,
            updated_at: Some(updated_at.to_string()),
            list: Vec::new(),
        }
    }

    /// 解析并校验清单文本。
    pub fn parse(raw: &str) -> anyhow::Result<Self> {
        let manifest: Self = serde_json::from_str(raw).map_err(|error| {
            CogxError::invalid_argument(format!("cogx-source.json is not valid JSON: {error}"))
        })?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// 校验清单结构、条目字段与唯一性。
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.schema_version != SOURCE_MANIFEST_SCHEMA_VERSION {
            return Err(CogxError::invalid_argument(format!(
                "unsupported cogx-source.json schema_version: {} (expected {})",
                self.schema_version, SOURCE_MANIFEST_SCHEMA_VERSION
            ))
            .into());
        }
        let mut seen: Vec<(String, String)> = Vec::new();
        for entry in &self.list {
            entry.validate()?;
            let key = (entry.kind.clone(), entry.id.as_str().to_string());
            if seen.contains(&key) {
                return Err(CogxError::invalid_argument(format!(
                    "duplicate cogx-source.json entry: {} {}",
                    entry.kind,
                    entry.id.as_str()
                ))
                .into());
            }
            seen.push(key);
        }
        Ok(())
    }

    /// 把插件条目按 `(type=plugin, id)` 合并进清单；同版本内容不同时拒绝。
    pub fn upsert_plugin(&mut self, entry: SourceManifestEntry) -> anyhow::Result<()> {
        if entry.kind != "plugin" {
            return Err(
                CogxError::invalid_argument("upsert_plugin requires entry type plugin").into(),
            );
        }
        entry.validate()?;
        if let Some(existing) = self
            .list
            .iter()
            .position(|item| item.kind == entry.kind && item.id == entry.id)
        {
            let current = &self.list[existing];
            if current.version == entry.version && current.sha256 != entry.sha256 {
                return Err(CogxError::invalid_argument(format!(
                    "plugin {} version {} already exists with different content; bump the version first",
                    entry.id.as_str(),
                    entry.version
                ))
                .into());
            }
            self.list[existing] = entry;
        } else {
            self.list.push(entry);
        }
        Ok(())
    }

    /// 按类型与插件名查找条目。
    pub fn find_plugin(&self, plugin_name: &PluginName) -> Option<&SourceManifestEntry> {
        self.list
            .iter()
            .find(|item| item.kind == "plugin" && item.id == *plugin_name)
    }

    /// 序列化为格式化 JSON 文本（末尾带换行）。
    pub fn to_json_string(&self) -> anyhow::Result<String> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        Ok(text)
    }
}

impl SourceManifestEntry {
    /// 校验单个条目：类型、版本、地址与 sha256。
    pub fn validate(&self) -> anyhow::Result<()> {
        if !SUPPORTED_TYPES.contains(&self.kind.as_str()) {
            return Err(CogxError::invalid_argument(format!(
                "unsupported cogx-source.json entry type: {}",
                self.kind
            ))
            .into());
        }
        if !is_valid_semver(&self.version) {
            return Err(CogxError::invalid_argument(format!(
                "invalid semver for {}: {}",
                self.id.as_str(),
                self.version
            ))
            .into());
        }
        validate_entry_url(&self.url)?;
        if !is_lower_hex_sha256(&self.sha256) {
            return Err(CogxError::invalid_argument(format!(
                "invalid sha256 for {}: expected 64 lowercase hex characters",
                self.id.as_str()
            ))
            .into());
        }
        Ok(())
    }
}

/// 校验清单条目地址：只接受 https 绝对地址或相对清单、不带越界的路径。
pub fn validate_entry_url(url: &str) -> anyhow::Result<()> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(
            CogxError::invalid_argument("cogx-source.json entry url must not be empty").into(),
        );
    }
    if trimmed.contains("://") {
        let parsed = Url::parse(trimmed).map_err(|error| {
            CogxError::invalid_argument(format!("invalid cogx-source.json entry url: {error}"))
        })?;
        if parsed.scheme() != "https" {
            return Err(
                CogxError::invalid_argument("cogx-source.json entry url must use https").into(),
            );
        }
        if parsed.host_str().is_none() {
            return Err(
                CogxError::invalid_argument("cogx-source.json entry url host is missing").into(),
            );
        }
        return Ok(());
    }
    if trimmed.starts_with('/') || trimmed.contains('\\') {
        return Err(CogxError::invalid_argument(
            "relative cogx-source.json entry url must be relative to cogx-source.json",
        )
        .into());
    }
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(CogxError::invalid_argument(format!(
                "invalid relative cogx-source.json entry url: {trimmed}"
            ))
            .into());
        }
    }
    Ok(())
}

/// 校验 64 位小写十六进制 sha256。
pub fn is_lower_hex_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// 校验 SemVer 风格版本号：`MAJOR.MINOR.PATCH[-prerelease][+build]`。
pub fn is_valid_semver(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed != value {
        return false;
    }
    let (without_build, build) = match trimmed.split_once('+') {
        Some((left, right)) => (left, Some(right)),
        None => (trimmed, None),
    };
    if let Some(build) = build
        && (build.is_empty() || !is_valid_identifiers(build, true))
    {
        return false;
    }
    let (core, prerelease) = match without_build.split_once('-') {
        Some((left, right)) => (left, Some(right)),
        None => (without_build, None),
    };
    if let Some(prerelease) = prerelease
        && (prerelease.is_empty() || !is_valid_identifiers(prerelease, false))
    {
        return false;
    }
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return false;
    }
    for part in parts {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
        if part.len() > 1 && part.starts_with('0') {
            return false;
        }
    }
    true
}

/// 比较两个 SemVer 版本号：主版本 → 次版本 → 补丁 → 预发布标识；构建元数据不参与比较。
/// 任一方格式非法时返回 `None`，调用方不据此判定版本高低。
pub fn compare_semver(left: &str, right: &str) -> Option<std::cmp::Ordering> {
    use std::cmp::Ordering;
    if !is_valid_semver(left) || !is_valid_semver(right) {
        return None;
    }
    let left_main = match left.split_once('+') {
        Some((main, _)) => main,
        None => left,
    };
    let right_main = match right.split_once('+') {
        Some((main, _)) => main,
        None => right,
    };
    let (left_core, left_pre) = match left_main.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (left_main, None),
    };
    let (right_core, right_pre) = match right_main.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (right_main, None),
    };
    let core_cmp = compare_semver_core(left_core, right_core);
    if core_cmp != Ordering::Equal {
        return Some(core_cmp);
    }
    match (left_pre, right_pre) {
        (None, None) => Some(Ordering::Equal),
        (None, Some(_)) => Some(Ordering::Greater),
        (Some(_), None) => Some(Ordering::Less),
        (Some(left_text), Some(right_text)) => Some(compare_prerelease(left_text, right_text)),
    }
}

// 比较主版本三段数字：无前导零，先比位数再按字典序比较即可避免溢出。
fn compare_semver_core(left: &str, right: &str) -> std::cmp::Ordering {
    let left_parts: Vec<&str> = left.split('.').collect();
    let right_parts: Vec<&str> = right.split('.').collect();
    for index in 0..3 {
        let left_part = if index < left_parts.len() {
            left_parts[index]
        } else {
            ""
        };
        let right_part = if index < right_parts.len() {
            right_parts[index]
        } else {
            ""
        };
        let ordering = left_part
            .len()
            .cmp(&right_part.len())
            .then_with(|| left_part.cmp(right_part));
        if ordering != std::cmp::Ordering::Equal {
            return ordering;
        }
    }
    std::cmp::Ordering::Equal
}

// 比较预发布段：点分标识符逐段比较，纯数字按数值比，数字标识小于字母标识，短列表更小。
fn compare_prerelease(left: &str, right: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let left_parts: Vec<&str> = left.split('.').collect();
    let right_parts: Vec<&str> = right.split('.').collect();
    let shared = left_parts.len().min(right_parts.len());
    for index in 0..shared {
        let left_part = left_parts[index];
        let right_part = right_parts[index];
        let left_numeric = left_part.bytes().all(|byte| byte.is_ascii_digit());
        let right_numeric = right_part.bytes().all(|byte| byte.is_ascii_digit());
        let ordering = if left_numeric && right_numeric {
            left_part
                .len()
                .cmp(&right_part.len())
                .then_with(|| left_part.cmp(right_part))
        } else if left_numeric {
            Ordering::Less
        } else if right_numeric {
            Ordering::Greater
        } else {
            left_part.cmp(right_part)
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    left_parts.len().cmp(&right_parts.len())
}

// 校验点分标识符：字母数字与连字符；预发布段不允许前导零纯数字。
fn is_valid_identifiers(value: &str, allow_leading_zero_numeric: bool) -> bool {
    for part in value.split('.') {
        if part.is_empty() {
            return false;
        }
        if !part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return false;
        }
        if !allow_leading_zero_numeric
            && part.len() > 1
            && part.starts_with('0')
            && part.bytes().all(|byte| byte.is_ascii_digit())
        {
            return false;
        }
    }
    true
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::SourceManifest;
    use super::SourceManifestEntry;
    use super::compare_semver;
    use super::is_valid_semver;
    use crate::contract::PluginName;
    use std::cmp::Ordering;

    fn sample_entry() -> anyhow::Result<SourceManifestEntry> {
        Ok(SourceManifestEntry {
            kind: "plugin".to_string(),
            id: PluginName::parse("hello-cogx")?,
            title: "Hello CogX".to_string(),
            description: "demo".to_string(),
            version: "1.0.0".to_string(),
            url: "https://github.com/mo7/plugins/releases/download/hello-cogx-v1.0.0/hello-cogx-1.0.0.zip".to_string(),
            sha256: "a".repeat(64),
            keywords: vec!["demo".to_string()],
            platforms: vec![],
        })
    }

    // 覆盖：SemVer 比较按主版本、预发布优先级与非法输入兜底。
    #[test]
    fn semver_comparison_orders_versions() {
        assert_eq!(compare_semver("1.0.0", "1.0.0"), Some(Ordering::Equal));
        assert_eq!(compare_semver("1.2.0", "1.1.9"), Some(Ordering::Greater));
        assert_eq!(compare_semver("1.0.0", "2.0.0"), Some(Ordering::Less));
        assert_eq!(compare_semver("1.0.0-alpha", "1.0.0"), Some(Ordering::Less));
        assert_eq!(
            compare_semver("1.0.0-alpha.1", "1.0.0-alpha.2"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_semver("1.0.0-beta", "1.0.0-alpha.9"),
            Some(Ordering::Greater)
        );
        assert_eq!(
            compare_semver("1.0.0+build.1", "1.0.0+build.2"),
            Some(Ordering::Equal)
        );
        assert_eq!(compare_semver("1.0", "1.0.0"), None);
        assert_eq!(compare_semver("1.0.0", "bad"), None);
    }

    // 覆盖：版本号校验严格按 SemVer 形态，允许预发布与构建元数据，拒绝前导零。
    #[test]
    fn semver_validation_accepts_valid_and_rejects_invalid() {
        for valid in [
            "1.0.0",
            "0.1.0",
            "1.2.3-beta.1",
            "1.2.3+build.5",
            "10.20.30",
        ] {
            assert!(is_valid_semver(valid), "should accept {valid}");
        }
        for invalid in [
            "", "1", "1.2", "v1.0.0", "1.2.3.4", "01.2.3", "1.2.3-", "1.2.3+",
        ] {
            assert!(!is_valid_semver(invalid), "should reject {invalid}");
        }
    }

    // 覆盖：初始清单生成、解析、合并插件条目与同版本冲突拒绝。
    #[test]
    fn manifest_merges_plugin_entry_and_rejects_same_version_conflict() -> anyhow::Result<()> {
        let mut manifest =
            SourceManifest::new_initial(" 测试源 ", "简介", "mo7", "2027-01-01T00:00:00Z");
        assert_eq!(manifest.title, "测试源");
        manifest.upsert_plugin(sample_entry()?)?;
        let text = manifest.to_json_string()?;
        let parsed = SourceManifest::parse(&text)?;
        assert_eq!(parsed.list.len(), 1);
        let found = parsed
            .find_plugin(&PluginName::parse("hello-cogx")?)
            .ok_or_else(|| anyhow::anyhow!("missing plugin"))?;
        assert_eq!(found.version, "1.0.0");

        let mut conflict = sample_entry()?;
        conflict.sha256 = "b".repeat(64);
        assert!(manifest.upsert_plugin(conflict).is_err());

        let mut next = sample_entry()?;
        next.version = "1.0.1".to_string();
        next.sha256 = "b".repeat(64);
        manifest.upsert_plugin(next)?;
        assert_eq!(manifest.list.len(), 1);
        assert_eq!(manifest.list[0].version, "1.0.1");
        Ok(())
    }

    // 覆盖：非法清单字段（schema、URL、sha256、重复条目）在解析或校验阶段拒绝。
    #[test]
    fn manifest_rejects_invalid_entries_and_schema() -> anyhow::Result<()> {
        let entry = sample_entry()?;
        let mut manifest = SourceManifest::new_initial("源", "", "", "2027-01-01T00:00:00Z");
        manifest.list.push(entry.clone());
        manifest.list.push(entry.clone());
        assert!(manifest.validate().is_err());

        let mut bad_url = entry.clone();
        bad_url.url = "http://example.com/a.zip".to_string();
        assert!(bad_url.validate().is_err());
        let mut bad_relative = entry.clone();
        bad_relative.url = "../a.zip".to_string();
        assert!(bad_relative.validate().is_err());
        let mut bad_hash = entry;
        bad_hash.sha256 = "XYZ".to_string();
        assert!(bad_hash.validate().is_err());

        let raw = r#"{"schema_version":2,"list":[]}"#;
        assert!(SourceManifest::parse(raw).is_err());
        Ok(())
    }
}
