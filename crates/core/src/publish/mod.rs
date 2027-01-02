//! 工坊发布核心逻辑：候选扫描与校验、行号定位、规范化打包、清单合并与发布结果视图。
//!
//! 文件全部经 `cogx_fs` 落盘；网络拉取由宿主适配层完成后再把文本交给这里校验与合并。

mod candidate;
mod verify;

pub use verify::verify_manifest_entry;

use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::time::SystemTime;

use base64::Engine;
use cogx_fs as fs;
use sha2::Digest;
use sha2::Sha256;

use candidate::build_plugin_zip;
use candidate::build_publish_candidate;

use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkshopGithubSourceView;
use crate::contract::WorkshopPublishCandidate;
use crate::contract::WorkshopPublishManifestResult;
use crate::contract::WorkshopPublishPackage;
use crate::contract::WorkshopPublishPrepareResult;
use crate::contract::WorkshopPublishViewResult;
use crate::contract::WorkshopSourceOption;
use crate::contract::WorkshopSourceTestResult;
use crate::contract::WorkspaceId;
use crate::error::CogxError;
use crate::file::path_to_text;
use crate::plugin::ScannedPlugin;
use crate::runtime::state::CoreRuntime;
use crate::source::GitHubSourceRecord;
use crate::source_manifest::SourceManifest;
use crate::source_manifest::SourceManifestEntry;
use crate::time::format_timestamp;
use crate::time::now_unix_ms;

// 按图标扩展名确定 data URL 的图片 MIME 类型；不在支持列表时返回 None。
fn icon_media_type(relative: &str) -> Option<&'static str> {
    let lower = relative.to_ascii_lowercase();
    if lower.ends_with(".png") {
        return Some("image/png");
    }
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        return Some("image/jpeg");
    }
    if lower.ends_with(".webp") {
        return Some("image/webp");
    }
    if lower.ends_with(".gif") {
        return Some("image/gif");
    }
    if lower.ends_with(".svg") {
        return Some("image/svg+xml");
    }
    if lower.ends_with(".ico") {
        return Some("image/x-icon");
    }
    None
}

// 计算字节内容的 sha256 十六进制小写字符串。
fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

// 生成本次 Release 的 Tag 与标题：单插件沿用插件名与版本，多插件使用时间戳批次信息。
fn release_metadata(
    source_title: &str,
    source_repo: &str,
    packages: &[ResolvedPublishPlugin],
) -> (String, String) {
    if packages.len() == 1 {
        let item = &packages[0];
        let version = item.scanned.meta.version.trim();
        let plugin_name = item.scanned.plugin_name.as_str();
        let display_title = if item.scanned.meta.title.trim().is_empty() {
            plugin_name
        } else {
            item.scanned.meta.title.trim()
        };
        let tag = format!("{plugin_name}-v{version}");
        let title = format!("{display_title} v{version}");
        return (tag, title);
    }
    let (_, timestamp) = format_timestamp(SystemTime::now());
    let digits: String = timestamp
        .chars()
        .filter(|item| item.is_ascii_digit())
        .collect();
    let tag = if digits.len() >= 14 {
        format!("release-{}-{}", &digits[0..8], &digits[8..14])
    } else {
        format!("release-{}", now_unix_ms())
    };
    let display_time = timestamp.get(0..16).unwrap_or("").replace('T', " ");
    let label = if source_title.trim().is_empty() {
        source_repo
    } else {
        source_title.trim()
    };
    (tag, format!("{label} {display_time}"))
}

// 解析后的待发布插件：工作区定位、插件标识与扫描结果。
struct ResolvedPublishPlugin {
    workspace_id: Option<WorkspaceId>,
    plugin_id: PluginId,
    scanned: ScannedPlugin,
}

// 在插件根目录中按插件名定位扫描结果；不存在时返回 NOT_FOUND。
fn scan_plugin_at(plugins_root: &Path, plugin_name: &PluginName) -> anyhow::Result<ScannedPlugin> {
    let plugins = crate::plugin::scan_plugins(plugins_root)?;
    for plugin in plugins {
        if plugin.plugin_name == *plugin_name {
            return Ok(plugin);
        }
    }
    Err(CogxError::not_found("plugin code is unavailable").into())
}

impl CoreRuntime {
    /// 列出可作为发布目标的 GitHub 源；挂载源等开发源不出现在发布源列表中。
    pub fn publish_sources(&self) -> Vec<WorkshopSourceOption> {
        let mut options: Vec<WorkshopSourceOption> = Vec::new();
        for (source_id, record) in self.mount_sources().github_sources() {
            options.push(WorkshopSourceOption {
                source_id,
                title: record.title,
                repo: record.repo,
                entry_count: record.entry_count,
            });
        }
        options
    }

    /// 打开发布候选的代码目录：支持工作区私有插件与挂载源插件；挂载源不要求工作区。
    pub fn publish_plugin_code_directory(
        &self,
        workspace_id: Option<&WorkspaceId>,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PathBuf> {
        let (scanned, _) = self.resolve_publish_plugin(workspace_id, plugin_id)?;
        Ok(scanned.directory)
    }

    /// 读取发布候选插件的图标并编码为 data URL；未声明或图标不合法时返回 None。
    pub fn publish_plugin_icon_data_url(
        &self,
        workspace_id: Option<&WorkspaceId>,
        plugin_id: &PluginId,
    ) -> anyhow::Result<Option<String>> {
        let (scanned, _) = self.resolve_publish_plugin(workspace_id, plugin_id)?;
        let Some(icon) = scanned.meta.icon.as_deref() else {
            return Ok(None);
        };
        let Some(relative) = crate::resolve_icon_path(&scanned.directory, icon) else {
            return Ok(None);
        };
        let Some(media_type) = icon_media_type(&relative) else {
            return Ok(None);
        };
        let bytes = fs::read(scanned.directory.join(&relative))?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok(Some(format!("data:{media_type};base64,{encoded}")))
    }

    /// 返回发布候选插件 `index.html` 的绝对路径，供宿主用系统打开方式打开。
    pub fn publish_plugin_index_file(
        &self,
        workspace_id: Option<&WorkspaceId>,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PathBuf> {
        let (scanned, _) = self.resolve_publish_plugin(workspace_id, plugin_id)?;
        let index_path = scanned.directory.join("index.html");
        let metadata = fs::metadata(&index_path).map_err(|error| {
            CogxError::not_found(format!(
                "plugin index.html is unavailable: {} ({error})",
                index_path.display()
            ))
        })?;
        if !metadata.is_file() {
            return Err(CogxError::not_found("plugin index.html is unavailable").into());
        }
        Ok(index_path)
    }

    // 解析候选插件的扫描信息与来源展示信息：工作区私有插件按工作区扫描，挂载源插件按挂载目录扫描。
    fn resolve_publish_plugin(
        &self,
        workspace_id: Option<&WorkspaceId>,
        plugin_id: &PluginId,
    ) -> anyhow::Result<(ScannedPlugin, String)> {
        let origin = plugin_id.source()?;
        let plugin_name = plugin_id.plugin_name()?;
        if origin.is_local() {
            let workspace_id = workspace_id.ok_or_else(|| {
                CogxError::invalid_argument("workspace_id is required for local plugin")
            })?;
            let record = self.workspace_record(workspace_id)?;
            let plugins_root = PathBuf::from(&record.path).join(".cogx").join("plugins");
            let scanned = scan_plugin_at(&plugins_root, &plugin_name)?;
            let title = if record.name.trim().is_empty() {
                origin.as_str().to_string()
            } else {
                record.name
            };
            return Ok((scanned, title));
        }
        if origin.is_mount() {
            let directory = self
                .mount_sources()
                .scan_entries()
                .into_iter()
                .find(|(source_id, _)| *source_id == origin)
                .map(|(_, path)| path)
                .ok_or_else(|| CogxError::not_found("mount source is unavailable"))?;
            let scanned = scan_plugin_at(&directory, &plugin_name)?;
            let title = self
                .mount_sources()
                .list()
                .into_iter()
                .find(|source| source.source_id == origin)
                .map(|source| source.title)
                .unwrap_or_else(|| origin.as_str().to_string());
            return Ok((scanned, title));
        }
        Err(
            CogxError::invalid_argument("only local workspace or mount plugins can be published")
                .into(),
        )
    }

    /// 列出所有工作区私有插件与挂载源插件候选，以及可作为发布目标的 GitHub 源。
    pub fn publish_view(&self) -> anyhow::Result<WorkshopPublishViewResult> {
        let mount_titles: HashMap<SourceId, String> = self
            .mount_sources()
            .list()
            .into_iter()
            .map(|source| (source.source_id, source.title))
            .collect();
        let mut candidates: Vec<WorkshopPublishCandidate> = Vec::new();
        for record in self.workspace_records() {
            let plugins_root = PathBuf::from(&record.path).join(".cogx").join("plugins");
            let Ok(plugins) = crate::plugin::scan_plugins(&plugins_root) else {
                continue;
            };
            let source_id = SourceId::local();
            let source_title = if record.name.trim().is_empty() {
                source_id.as_str().to_string()
            } else {
                record.name.clone()
            };
            for plugin in plugins {
                let plugin_id = PluginId::from_parts(&source_id, &plugin.plugin_name);
                candidates.push(build_publish_candidate(
                    Some(record.workspace_id.clone()),
                    plugin_id,
                    source_id.clone(),
                    source_title.clone(),
                    &plugin,
                ));
            }
        }
        for (source_id, directory) in self.mount_sources().scan_entries() {
            let Ok(plugins) = crate::plugin::scan_plugins(&directory) else {
                continue;
            };
            let source_title = mount_titles
                .get(&source_id)
                .cloned()
                .unwrap_or_else(|| source_id.as_str().to_string());
            for plugin in plugins {
                let plugin_id = PluginId::from_parts(&source_id, &plugin.plugin_name);
                candidates.push(build_publish_candidate(
                    None,
                    plugin_id,
                    source_id.clone(),
                    source_title.clone(),
                    &plugin,
                ));
            }
        }
        candidates.sort_by(|left, right| {
            let by_source = left.source_title.cmp(&right.source_title);
            if by_source != std::cmp::Ordering::Equal {
                return by_source;
            }
            let by_name = left.plugin_name.as_str().cmp(right.plugin_name.as_str());
            if by_name != std::cmp::Ordering::Equal {
                return by_name;
            }
            let left_workspace = left
                .workspace_id
                .as_ref()
                .map(|item| item.as_str())
                .unwrap_or("");
            let right_workspace = right
                .workspace_id
                .as_ref()
                .map(|item| item.as_str())
                .unwrap_or("");
            left_workspace.cmp(right_workspace)
        });
        Ok(WorkshopPublishViewResult {
            sources: self.publish_sources(),
            candidates,
        })
    }

    /// 已登记 GitHub 源的列表视图。
    pub fn github_sources_view(&self) -> Vec<WorkshopGithubSourceView> {
        let mut items: Vec<WorkshopGithubSourceView> = Vec::new();
        for (source_id, record) in self.mount_sources().github_sources() {
            items.push(WorkshopGithubSourceView {
                source_id,
                title: record.title,
                description: record.description,
                author: record.author,
                repo: record.repo,
                entry_count: record.entry_count,
                updated_at: record.manifest_updated_at,
            });
        }
        items
    }

    /// 发布暂存目录：`~/.cogx_global/cache/publish/<source_id>/<plugin_id>/`。
    pub fn publish_staging_dir(
        &self,
        source_id: &SourceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PathBuf> {
        Ok(self
            .publish_source_staging_dir(source_id)?
            .join(plugin_id.as_str()))
    }

    // 单个发布源的暂存根：`~/.cogx_global/cache/publish/<source_id>/`。
    fn publish_source_staging_dir(&self, source_id: &SourceId) -> anyhow::Result<PathBuf> {
        let global_root = self
            .global_root()
            .ok_or_else(|| CogxError::internal("global root is unavailable"))?;
        Ok(global_root
            .join("cache")
            .join("publish")
            .join(source_id.as_str()))
    }

    /// 生成一个或多个插件包：校验候选、打包 zip、计算 sha256、合并远程 cogx-source.json 并写入暂存目录。
    pub fn prepare_publish(
        &self,
        source_id: &SourceId,
        plugins: &[(Option<WorkspaceId>, PluginId)],
        remote_manifest: &str,
    ) -> anyhow::Result<WorkshopPublishPrepareResult> {
        if plugins.is_empty() {
            return Err(CogxError::invalid_argument("至少选择一个要发布的插件").into());
        }
        let source = self
            .mount_sources()
            .github_source(source_id)
            .ok_or_else(|| {
                CogxError::not_found(format!("github source not found: {}", source_id.as_str()))
            })?;
        let mut resolved: Vec<ResolvedPublishPlugin> = Vec::new();
        let mut seen_names: Vec<String> = Vec::new();
        for (workspace_id, plugin_id) in plugins {
            let (scanned, source_title) =
                self.resolve_publish_plugin(workspace_id.as_ref(), plugin_id)?;
            let candidate = build_publish_candidate(
                workspace_id.clone(),
                plugin_id.clone(),
                plugin_id.source()?,
                source_title,
                &scanned,
            );
            if let Some(problem) = candidate.problems.first() {
                return Err(CogxError::invalid_argument(format!(
                    "plugin is not publishable: {} ({})",
                    problem.field, problem.code
                ))
                .into());
            }
            let plugin_name = scanned.plugin_name.as_str().to_string();
            if seen_names.contains(&plugin_name) {
                return Err(CogxError::invalid_argument(format!(
                    "duplicate plugin in publish batch: {plugin_name}"
                ))
                .into());
            }
            seen_names.push(plugin_name);
            resolved.push(ResolvedPublishPlugin {
                workspace_id: workspace_id.clone(),
                plugin_id: plugin_id.clone(),
                scanned,
            });
        }

        let mut manifest = SourceManifest::parse(remote_manifest)?;
        if manifest.title.trim().is_empty() {
            manifest.title = source.title.clone();
        }
        let (release_tag, release_title) = release_metadata(&source.title, &source.repo, &resolved);
        // 重复生成完全覆盖：先清空该源旧的暂存目录，再写入本次全部插件包。
        let source_staging_dir = self.publish_source_staging_dir(source_id)?;
        if source_staging_dir.exists() {
            fs::remove_dir_all(&source_staging_dir)?;
        }
        fs::create_dir_all(&source_staging_dir)?;
        let mut packages: Vec<WorkshopPublishPackage> = Vec::new();
        let mut staging_dirs: Vec<PathBuf> = Vec::new();
        for item in &resolved {
            let scanned = &item.scanned;
            let version = scanned.meta.version.clone();
            let plugin_name = scanned.plugin_name.clone();
            let asset_name = format!("{}-{}.zip", plugin_name.as_str(), version);
            let asset_url = format!(
                "https://github.com/{}/releases/download/{}/{}",
                source.repo, release_tag, asset_name
            );
            let staging_dir = self.publish_staging_dir(source_id, &item.plugin_id)?;
            fs::create_dir_all(&staging_dir)?;
            let zip_path = staging_dir.join(&asset_name);
            let zip_size = build_plugin_zip(&scanned.directory, &plugin_name, &zip_path)?;
            let zip_bytes = fs::read(&zip_path)?;
            let sha256 = sha256_hex(&zip_bytes);
            let entry = SourceManifestEntry {
                kind: "plugin".to_string(),
                id: plugin_name.clone(),
                title: scanned.meta.title.clone(),
                description: scanned.meta.description.clone(),
                version: version.clone(),
                url: asset_url.clone(),
                sha256: sha256.clone(),
                keywords: scanned.meta.keywords.clone(),
                platforms: Vec::new(),
            };
            manifest.upsert_plugin(entry)?;
            packages.push(WorkshopPublishPackage {
                workspace_id: item.workspace_id.clone(),
                plugin_id: item.plugin_id.clone(),
                plugin_name,
                title: scanned.meta.title.clone(),
                version,
                asset_name,
                asset_url,
                staging_dir: path_to_text(&staging_dir)?,
                zip_path: path_to_text(&zip_path)?,
                zip_size,
                sha256,
            });
            staging_dirs.push(staging_dir);
        }
        let (_, timestamp) = format_timestamp(SystemTime::now());
        manifest.updated_at = Some(timestamp);
        let source_json = manifest.to_json_string()?;
        for staging_dir in &staging_dirs {
            fs::write(staging_dir.join("cogx-source.json"), source_json.as_bytes())?;
        }
        Ok(WorkshopPublishPrepareResult {
            source_id: source_id.clone(),
            source_title: source.title.clone(),
            release_tag,
            release_title,
            packages,
            source_json,
            entry_count: manifest.list.len() as u64,
        })
    }

    /// 按用户填写并检测通过的下载地址刷新本地 cogx-source.json，并写回各插件包暂存目录。
    pub fn publish_manifest_with_urls(
        &self,
        source_id: &SourceId,
        packages: &[(Option<WorkspaceId>, PluginId, String)],
        remote_manifest: &str,
    ) -> anyhow::Result<WorkshopPublishManifestResult> {
        if packages.is_empty() {
            return Err(CogxError::invalid_argument("至少选择一个要发布的插件").into());
        }
        let source = self
            .mount_sources()
            .github_source(source_id)
            .ok_or_else(|| {
                CogxError::not_found(format!("github source not found: {}", source_id.as_str()))
            })?;
        let mut manifest = SourceManifest::parse(remote_manifest)?;
        if manifest.title.trim().is_empty() {
            manifest.title = source.title.clone();
        }
        let mut seen_names: Vec<String> = Vec::new();
        let mut staging_dirs: Vec<PathBuf> = Vec::new();
        for (workspace_id, plugin_id, asset_url) in packages {
            let url = asset_url.trim();
            if !url.starts_with("https://") {
                return Err(CogxError::invalid_argument(
                    "插件包下载地址必须是 https 开头的完整地址",
                )
                .into());
            }
            crate::source_manifest::validate_entry_url(url)?;
            let (scanned, source_title) =
                self.resolve_publish_plugin(workspace_id.as_ref(), plugin_id)?;
            let candidate = build_publish_candidate(
                workspace_id.clone(),
                plugin_id.clone(),
                plugin_id.source()?,
                source_title,
                &scanned,
            );
            if let Some(problem) = candidate.problems.first() {
                return Err(CogxError::invalid_argument(format!(
                    "plugin is not publishable: {} ({})",
                    problem.field, problem.code
                ))
                .into());
            }
            let plugin_name = scanned.plugin_name.clone();
            let name_text = plugin_name.as_str().to_string();
            if seen_names.contains(&name_text) {
                return Err(CogxError::invalid_argument(format!(
                    "duplicate plugin in publish batch: {name_text}"
                ))
                .into());
            }
            seen_names.push(name_text);
            let version = scanned.meta.version.clone();
            let asset_name = format!("{}-{}.zip", plugin_name.as_str(), version);
            let staging_dir = self.publish_staging_dir(source_id, plugin_id)?;
            let zip_path = staging_dir.join(&asset_name);
            if !zip_path.is_file() {
                return Err(CogxError::not_found("插件包不存在，请先生成插件包").into());
            }
            let zip_bytes = fs::read(&zip_path)?;
            let sha256 = sha256_hex(&zip_bytes);
            let entry = SourceManifestEntry {
                kind: "plugin".to_string(),
                id: plugin_name,
                title: scanned.meta.title.clone(),
                description: scanned.meta.description.clone(),
                version,
                url: url.to_string(),
                sha256,
                keywords: scanned.meta.keywords.clone(),
                platforms: Vec::new(),
            };
            manifest.upsert_plugin(entry)?;
            staging_dirs.push(staging_dir);
        }
        let (_, timestamp) = format_timestamp(SystemTime::now());
        manifest.updated_at = Some(timestamp);
        let source_json = manifest.to_json_string()?;
        for staging_dir in &staging_dirs {
            fs::write(staging_dir.join("cogx-source.json"), source_json.as_bytes())?;
        }
        Ok(WorkshopPublishManifestResult {
            source_json,
            entry_count: manifest.list.len() as u64,
        })
    }

    /// 登记或刷新 GitHub 源记录（建源测试与发布验证共用）。
    pub fn register_github_source(
        &self,
        source_id: &SourceId,
        repo: &str,
        manifest: &SourceManifest,
    ) -> anyhow::Result<WorkshopSourceTestResult> {
        let existing = self.mount_sources().github_source(source_id);
        let now = now_unix_ms();
        // 远程清单标题为空时沿用已有名称，仍为空则回退仓库名，避免刷新快照把展示名清空。
        let manifest_title = manifest.title.trim();
        let existing_title = existing
            .as_ref()
            .map(|item| item.title.trim().to_string())
            .unwrap_or_default();
        let title = if !manifest_title.is_empty() {
            manifest_title.to_string()
        } else if !existing_title.is_empty() {
            existing_title
        } else {
            repo.to_string()
        };
        let record = GitHubSourceRecord {
            title: title.clone(),
            description: manifest.description.clone(),
            author: manifest.author.clone(),
            repo: repo.to_string(),
            created_at: existing.as_ref().map(|item| item.created_at).unwrap_or(now),
            updated_at: now,
            manifest_updated_at: manifest.updated_at.clone(),
            entry_count: manifest.list.len() as u64,
        };
        self.mount_sources()
            .save_github_source(source_id, &record)?;
        Ok(WorkshopSourceTestResult {
            source_id: source_id.clone(),
            repo: repo.to_string(),
            title,
            description: record.description,
            author: record.author,
            entry_count: record.entry_count,
            updated_at: record.manifest_updated_at,
        })
    }
}
