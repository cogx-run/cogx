//! 工坊发布核心逻辑：候选扫描与校验、行号定位、规范化打包、清单合并与发布结果视图。
//!
//! 文件全部经 `cogx_fs` 落盘；网络拉取由宿主适配层完成后再把文本交给这里校验与合并。

use std::collections::HashMap;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::time::SystemTime;

use cogx_fs as fs;
use sha2::Digest;
use sha2::Sha256;

use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkshopOpenPublishDirParams;
use crate::contract::WorkshopPublishCandidate;
use crate::contract::WorkshopPublishLineHints;
use crate::contract::WorkshopPublishPrepareResult;
use crate::contract::WorkshopPublishProblem;
use crate::contract::WorkshopPublishVerifyResult;
use crate::contract::WorkshopPublishViewResult;
use crate::contract::WorkshopSourceKind;
use crate::contract::WorkshopSourceOption;
use crate::contract::WorkshopSourceTestResult;
use crate::contract::WorkspaceId;
use crate::error::CogxError;
use crate::file::is_hidden_name;
use crate::file::path_to_text;
use crate::plugin::RESERVED_API_SEGMENT;
use crate::plugin::ScannedPlugin;
use crate::runtime::state::CoreRuntime;
use crate::source::GitHubSourceRecord;
use crate::source_manifest::SourceManifest;
use crate::source_manifest::SourceManifestEntry;
use crate::source_manifest::is_valid_semver;
use crate::time::format_timestamp;
use crate::time::now_unix_ms;

/// 扫描 `index.html` 内 `#cogx-meta` 各字段所在行（1 起），供 UI 告知用户到源码对应行修改。
fn index_line_hints(directory: &Path) -> WorkshopPublishLineHints {
    let mut hints = WorkshopPublishLineHints::default();
    let Ok(text) = fs::read_to_string(directory.join("index.html")) else {
        return hints;
    };
    let mut in_meta = false;
    for (index, line) in text.lines().enumerate() {
        if !in_meta {
            if line.contains("<script") && line.contains("cogx-meta") {
                in_meta = true;
            } else {
                continue;
            }
        }
        let number = (index + 1) as u32;
        if hints.title.is_none() && line.contains("\"title\"") {
            hints.title = Some(number);
        }
        if hints.version.is_none() && line.contains("\"version\"") {
            hints.version = Some(number);
        }
        if hints.description.is_none() && line.contains("\"description\"") {
            hints.description = Some(number);
        }
        if hints.author.is_none() && line.contains("\"author\"") {
            hints.author = Some(number);
        }
        if hints.keywords.is_none() && line.contains("\"keywords\"") {
            hints.keywords = Some(number);
        }
        if hints.icon.is_none() && line.contains("\"icon\"") {
            hints.icon = Some(number);
        }
        if line.contains("</script>") {
            break;
        }
    }
    hints
}

/// 汇总插件声明权限的只读摘要行，供发布页展示。
fn permission_lines(meta: &crate::contract::PluginMeta) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for item in &meta.permissions.network {
        let reason = item.reason.as_deref().unwrap_or("未填写用途");
        lines.push(format!("network · {} · {reason}", item.host));
    }
    for item in &meta.permissions.workspace {
        let reason = item.reason.as_deref().unwrap_or("未填写用途");
        lines.push(format!("workspace · {} · {reason}", item.access));
    }
    if let Some(item) = &meta.permissions.csp.static_assets {
        let reason = item.reason.as_deref().unwrap_or("未填写用途");
        lines.push(format!("csp.static · {reason}"));
    }
    lines
}

/// 由扫描信息构建发布候选视图：只读字段、行号与校验问题。
pub fn build_publish_candidate(
    plugin_id: PluginId,
    source_id: SourceId,
    source_title: String,
    source_kind: WorkshopSourceKind,
    scanned: &ScannedPlugin,
) -> WorkshopPublishCandidate {
    let meta = &scanned.meta;
    let lines = index_line_hints(&scanned.directory);
    let mut problems: Vec<WorkshopPublishProblem> = Vec::new();
    if meta.title.trim().is_empty() {
        problems.push(WorkshopPublishProblem {
            field: "title".to_string(),
            code: "missing_title".to_string(),
            line: lines.title,
        });
    }
    if !is_valid_semver(&meta.version) {
        problems.push(WorkshopPublishProblem {
            field: "version".to_string(),
            code: "invalid_version".to_string(),
            line: lines.version,
        });
    }
    let publishable = problems.is_empty();
    WorkshopPublishCandidate {
        plugin_id,
        plugin_name: scanned.plugin_name.clone(),
        source_id,
        source_title,
        source_kind,
        title: meta.title.clone(),
        version: meta.version.clone(),
        description: meta.description.clone(),
        author: meta.author.clone(),
        keywords: meta.keywords.clone(),
        icon: meta.icon.clone(),
        permission_lines: permission_lines(meta),
        lines,
        problems,
        publishable,
    }
}

// 目录遍历：收集插件目录内全部文件与目录，跳过隐藏项与保留项，拒绝符号链接。
fn collect_zip_entries(
    root: &Path,
    current: &Path,
    relative: &str,
    entries: &mut Vec<(String, PathBuf, bool)>,
) -> anyhow::Result<()> {
    let read_dir = fs::read_dir(current)?;
    let mut children: Vec<fs::DirEntry> = Vec::new();
    for entry in read_dir {
        let entry = entry?;
        children.push(entry);
    }
    children.sort_by_key(|entry| entry.file_name());
    for entry in children {
        let file_name = match entry.file_name().into_string() {
            Ok(value) => value,
            Err(_) => {
                return Err(CogxError::invalid_argument("插件文件名必须为 UTF-8").into());
            }
        };
        if is_hidden_name(&file_name) {
            continue;
        }
        if file_name == RESERVED_API_SEGMENT {
            return Err(
                CogxError::invalid_argument("插件目录中不能包含保留路径 __plugin_api").into(),
            );
        }
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            return Err(CogxError::invalid_argument(format!(
                "插件目录中不能包含符号链接：{relative}{file_name}"
            ))
            .into());
        }
        let next_relative = if relative.is_empty() {
            file_name.clone()
        } else {
            format!("{relative}/{file_name}")
        };
        let path = entry.path();
        if file_type.is_dir() {
            entries.push((next_relative.clone(), path.clone(), true));
            collect_zip_entries(root, &path, &next_relative, entries)?;
        } else if file_type.is_file() {
            entries.push((next_relative, path, false));
        }
    }
    let _ = root;
    Ok(())
}

// 打包插件为顶层 `<插件名>/` 的规范化 zip；写盘后返回文件字节数。
fn build_plugin_zip(
    directory: &Path,
    plugin_name: &PluginName,
    zip_path: &Path,
) -> anyhow::Result<u64> {
    let mut entries: Vec<(String, PathBuf, bool)> = Vec::new();
    collect_zip_entries(directory, directory, "", &mut entries)?;
    let file = fs::File::create(zip_path)?;
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    let prefix = format!("{}/", plugin_name.as_str());
    for (relative, path, is_dir) in entries {
        let name = format!("{prefix}{relative}");
        if is_dir {
            writer.add_directory(format!("{name}/"), options)?;
            continue;
        }
        writer.start_file(name, options)?;
        let mut input = fs::File::open(&path)?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            writer.write_all(&buffer[..read])?;
        }
    }
    writer.finish()?;
    let metadata = fs::metadata(zip_path)?;
    Ok(metadata.len())
}

impl CoreRuntime {
    /// 列出可作为发布目标的 GitHub 源；挂载源等开发源不出现在发布源列表中。
    pub fn publish_sources(&self) -> Vec<WorkshopSourceOption> {
        let mut options: Vec<WorkshopSourceOption> = Vec::new();
        for (source_id, record) in self.mount_sources().github_sources() {
            options.push(WorkshopSourceOption {
                source_id,
                title: record.title,
                kind: WorkshopSourceKind::Github,
                eligible: true,
                repo: Some(record.repo),
                entry_count: Some(record.entry_count),
            });
        }
        options
    }

    /// 打开发布候选的代码目录：支持工作区私有插件与挂载源插件。
    pub fn publish_plugin_code_directory(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PathBuf> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let source = plugin_id.source()?;
        if !source.is_local() && !source.is_mount() {
            return Err(CogxError::invalid_argument(
                "only local workspace or mount plugins have a publishable code directory",
            )
            .into());
        }
        let scanned = runtime
            .scanned_snapshot()
            .get(plugin_id)
            .cloned()
            .ok_or_else(|| CogxError::not_found("plugin code is unavailable"))?;
        Ok(scanned.directory)
    }

    /// 列出当前工作区可发布的本地插件候选与全部已添加源。
    pub fn publish_view(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkshopPublishViewResult> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let workspace_name = runtime.record().name.clone();
        let mount_titles: HashMap<SourceId, String> = self
            .mount_sources()
            .list()
            .into_iter()
            .map(|source| (source.source_id, source.title))
            .collect();
        let mut candidates: Vec<WorkshopPublishCandidate> = Vec::new();
        for target in runtime.ordered_targets() {
            let Some(scanned) = target.scanned.as_ref() else {
                continue;
            };
            let Ok(source_id) = target.plugin_id.source() else {
                continue;
            };
            let (source_kind, source_title) = if source_id.is_local() {
                (
                    WorkshopSourceKind::Local,
                    if workspace_name.trim().is_empty() {
                        source_id.as_str().to_string()
                    } else {
                        workspace_name.clone()
                    },
                )
            } else if source_id.is_mount() {
                (
                    WorkshopSourceKind::Mount,
                    mount_titles
                        .get(&source_id)
                        .cloned()
                        .unwrap_or_else(|| source_id.as_str().to_string()),
                )
            } else {
                continue;
            };
            candidates.push(build_publish_candidate(
                target.plugin_id.clone(),
                source_id,
                source_title,
                source_kind,
                scanned,
            ));
        }
        Ok(WorkshopPublishViewResult {
            sources: self.publish_sources(),
            candidates,
        })
    }

    /// 发布暂存目录：`~/.cogx_global/cache/publish/<source_id>/<plugin_id>/`。
    pub fn publish_staging_dir(
        &self,
        source_id: &SourceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PathBuf> {
        let global_root = self
            .global_root()
            .ok_or_else(|| CogxError::internal("global root is unavailable"))?;
        Ok(global_root
            .join("cache")
            .join("publish")
            .join(source_id.as_str())
            .join(plugin_id.as_str()))
    }

    /// 生成发布产物：校验候选、打包 zip、计算 sha256、合并远程 cogx-source.json 并写入暂存目录。
    pub fn prepare_publish(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        source_id: &SourceId,
        remote_manifest: &str,
    ) -> anyhow::Result<WorkshopPublishPrepareResult> {
        let source = self
            .mount_sources()
            .github_source(source_id)
            .ok_or_else(|| {
                CogxError::not_found(format!("github source not found: {}", source_id.as_str()))
            })?;
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = runtime
            .scanned_snapshot()
            .get(plugin_id)
            .cloned()
            .ok_or_else(|| CogxError::not_found("plugin code is unavailable"))?;
        let origin_source = plugin_id.source()?;
        if !origin_source.is_local() && !origin_source.is_mount() {
            return Err(CogxError::invalid_argument(
                "only local workspace or mount plugins can be published",
            )
            .into());
        }
        let workspace_name = runtime.record().name.clone();
        let mount_title = self
            .mount_sources()
            .list()
            .into_iter()
            .find(|item| item.source_id == origin_source)
            .map(|item| item.title)
            .unwrap_or_else(|| origin_source.as_str().to_string());
        let (kind, source_title) = if origin_source.is_local() {
            (
                WorkshopSourceKind::Local,
                if workspace_name.trim().is_empty() {
                    origin_source.as_str().to_string()
                } else {
                    workspace_name
                },
            )
        } else {
            (WorkshopSourceKind::Mount, mount_title)
        };
        let candidate = build_publish_candidate(
            plugin_id.clone(),
            origin_source,
            source_title,
            kind,
            &scanned,
        );
        if let Some(problem) = candidate.problems.first() {
            return Err(CogxError::invalid_argument(format!(
                "plugin is not publishable: {} ({})",
                problem.field, problem.code
            ))
            .into());
        }

        let mut manifest = SourceManifest::parse(remote_manifest)?;
        if manifest.title.trim().is_empty() {
            manifest.title = source.title.clone();
        }
        let version = scanned.meta.version.clone();
        let plugin_name = scanned.plugin_name.clone();
        let tag = format!("{}-v{}", plugin_name.as_str(), version);
        let asset_name = format!("{}-{}.zip", plugin_name.as_str(), version);
        let asset_url = format!(
            "https://github.com/{}/releases/download/{}/{}",
            source.repo, tag, asset_name
        );

        let staging_dir = self.publish_staging_dir(source_id, plugin_id)?;
        if staging_dir.exists() {
            fs::remove_dir_all(&staging_dir)?;
        }
        fs::create_dir_all(&staging_dir)?;
        let zip_path = staging_dir.join(&asset_name);
        let zip_size = build_plugin_zip(&scanned.directory, &plugin_name, &zip_path)?;
        let zip_bytes = fs::read(&zip_path)?;
        let digest = Sha256::digest(&zip_bytes);
        let sha256: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();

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
        let (_, timestamp) = format_timestamp(SystemTime::now());
        manifest.updated_at = Some(timestamp);
        let source_json = manifest.to_json_string()?;
        fs::write(staging_dir.join("cogx-source.json"), source_json.as_bytes())?;

        Ok(WorkshopPublishPrepareResult {
            source_id: source_id.clone(),
            source_title: source.title.clone(),
            plugin_id: plugin_id.clone(),
            plugin_name,
            version,
            tag,
            asset_name,
            asset_url,
            staging_dir: path_to_text(&staging_dir)?,
            zip_path: path_to_text(&zip_path)?,
            zip_size,
            sha256,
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
        let record = GitHubSourceRecord {
            title: manifest.title.clone(),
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
            title: record.title,
            description: record.description,
            author: record.author,
            entry_count: record.entry_count,
            updated_at: record.manifest_updated_at,
        })
    }
}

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

/// 获取发布暂存目录路径（供宿主打开目录时复用同一推导规则）。
pub fn staging_dir_for(
    core: &CoreRuntime,
    params: &WorkshopOpenPublishDirParams,
) -> anyhow::Result<PathBuf> {
    core.publish_staging_dir(&params.source_id, &params.plugin_id)
}
