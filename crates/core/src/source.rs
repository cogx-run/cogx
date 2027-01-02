//! 挂载源登记与扫描：全局 `sources/<来源>.json` 一源一文件，本地目录 0–1 级原路径扫描。
//!
//! 挂载源标识为 `mount-<32hex>`：优先读取源目录内 `.cogx-source.json` 清单的稳定标识（首次登记生成并写回，
//! 目录拷贝到其它机器仍保持同一标识）；目录只读且无清单时退回规范化路径的 128 位 SHA-256 哈希。
//! 不合规目录名直接忽略，除首次写入清单外不改动用户的挂载目录。

use cogx_fs as fs;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::Deserialize;
use serde::Serialize;

use crate::contract::MountPluginView;
use crate::contract::MountSourceView;
use crate::contract::MountThemeView;
use crate::contract::MountUiView;
use crate::contract::SourceId;
use crate::error::CogxError;
use crate::file::path_to_text;
use crate::file::write_json_atomic;
use crate::lock_recover;
use manifest::resolve_mount_source_id;

use scan::MountScanSnapshot;
use scan::default_mount_title;
use scan::mount_title_or_default;
use scan::scan_mount_directory;

mod manifest;
mod scan;

/// 挂载源名称最大字符数。
const MOUNT_SOURCE_TITLE_MAX_CHARS: usize = 80;

/// 挂载源落盘文件内容：文件名即来源标识，内部不重复存。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct MountSourceFile {
    /// 用户给挂载源起的名称；旧记录缺失时回退目录名。
    #[serde(default)]
    title: String,
    /// 规范化的本地目录绝对路径。
    path: String,
    /// 登记时间（Unix 毫秒）。
    created_at: i64,
    /// 最近一次扫描更新时间（Unix 毫秒）。
    updated_at: i64,
    /// 最近一次扫描到的插件摘要。
    #[serde(default)]
    plugins: Vec<MountPluginView>,
    /// 最近一次扫描到的主题摘要。
    #[serde(default)]
    themes: Vec<MountThemeView>,
    /// 最近一次扫描到的 UI 包摘要。
    #[serde(default)]
    uis: Vec<MountUiView>,
}

/// GitHub 源清单条目的轻量快照：供离线插件列表与展示使用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubEntryRecord {
    /// 内容类型：`plugin` / `theme` / `ui`。
    pub kind: String,
    /// 内容名。
    pub id: String,
    /// 展示标题。
    #[serde(default)]
    pub title: String,
    /// 简介。
    #[serde(default)]
    pub description: String,
    /// 版本。
    pub version: String,
    /// 包下载地址。
    pub url: String,
    /// 包 sha256。
    #[serde(default)]
    pub sha256: String,
    /// 关键词。
    #[serde(default)]
    pub keywords: Vec<String>,
}

/// GitHub 源登记记录：落在 `sources/<github-id>.json`，保存仓库与最近一次清单摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitHubSourceRecord {
    /// 源展示名称。
    #[serde(default)]
    pub title: String,
    /// 源简介。
    #[serde(default)]
    pub description: String,
    /// 源作者。
    #[serde(default)]
    pub author: String,
    /// 归一化仓库 `owner/repo`。
    pub repo: String,
    /// 登记时间（Unix 毫秒）。
    pub created_at: i64,
    /// 最近一次清单更新时间（Unix 毫秒）。
    pub updated_at: i64,
    /// 清单中的 `updated_at` 字段。
    #[serde(default)]
    pub manifest_updated_at: Option<String>,
    /// 清单条目数量。
    #[serde(default)]
    pub entry_count: u64,
    /// 最近一次清单条目快照；旧记录为空。
    #[serde(default)]
    pub entries: Vec<GitHubEntryRecord>,
}

struct MountSourceState {
    sources: HashMap<SourceId, MountSourceFile>,
    github_sources: HashMap<SourceId, GitHubSourceRecord>,
}

/// 挂载源登记表：内存镜像 + `~/.cogx_global/sources/` 落盘。
pub struct MountSourceRegistry {
    /// `sources/` 目录路径。
    root: PathBuf,
    /// 来源标识到登记记录的内存映射。
    state: Mutex<MountSourceState>,
    /// 加载阶段发现的损坏记录警告。
    load_warning: Option<String>,
}

impl MountSourceRegistry {
    /// 从 `sources/` 目录加载全部挂载源与 GitHub 源；损坏文件跳过并记录警告。
    pub fn load(root: PathBuf) -> Self {
        let mut sources: HashMap<SourceId, MountSourceFile> = HashMap::new();
        let mut github_sources: HashMap<SourceId, GitHubSourceRecord> = HashMap::new();
        let mut warnings: Vec<String> = Vec::new();
        match fs::read_dir(&root) {
            Ok(entries) => {
                let mut paths: Vec<PathBuf> = Vec::new();
                for entry in entries {
                    let entry = match entry {
                        Ok(value) => value,
                        Err(error) => {
                            warnings.push(format!("failed to read source entry: {error}"));
                            continue;
                        }
                    };
                    let file_type = match entry.file_type() {
                        Ok(value) => value,
                        Err(_) => continue,
                    };
                    if file_type.is_file() {
                        paths.push(entry.path());
                    }
                }
                paths.sort();
                for path in paths {
                    let Some(file_name) = path.file_name().and_then(|value| value.to_str()) else {
                        continue;
                    };
                    let Some(stem) = file_name.strip_suffix(".json") else {
                        continue;
                    };
                    let Ok(source_id) = SourceId::parse(stem) else {
                        continue;
                    };
                    if !source_id.is_mount() && !source_id.is_github() {
                        continue;
                    }
                    let raw = match fs::read_to_string(&path) {
                        Ok(value) => value,
                        Err(error) => {
                            warnings.push(format!(
                                "failed to read source record {}: {error}",
                                path.display()
                            ));
                            continue;
                        }
                    };
                    if source_id.is_mount() {
                        match serde_json::from_str::<MountSourceFile>(&raw) {
                            Ok(record) => {
                                sources.insert(source_id, record);
                            }
                            Err(error) => {
                                warnings.push(format!(
                                    "source record is corrupted {}: {error}",
                                    path.display()
                                ));
                            }
                        }
                    } else {
                        match serde_json::from_str::<GitHubSourceRecord>(&raw) {
                            Ok(record) => {
                                github_sources.insert(source_id, record);
                            }
                            Err(error) => {
                                warnings.push(format!(
                                    "source record is corrupted {}: {error}",
                                    path.display()
                                ));
                            }
                        }
                    }
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => warnings.push(format!(
                "failed to read source directory {}: {error}",
                root.display()
            )),
        }
        let load_warning = if warnings.is_empty() {
            None
        } else {
            Some(warnings.join("; "))
        };
        Self {
            root,
            state: Mutex::new(MountSourceState {
                sources,
                github_sources,
            }),
            load_warning,
        }
    }

    /// 加载阶段产生的警告文本。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 列出全部已登记的 GitHub 源，按来源标识排序。
    pub fn github_sources(&self) -> Vec<(SourceId, GitHubSourceRecord)> {
        let state = lock_recover(&self.state);
        let mut items: Vec<(SourceId, GitHubSourceRecord)> = Vec::new();
        for (source_id, record) in &state.github_sources {
            items.push((source_id.clone(), record.clone()));
        }
        items.sort_by(|left, right| left.0.cmp(&right.0));
        items
    }

    /// 读取指定 GitHub 源登记记录。
    pub fn github_source(&self, source_id: &SourceId) -> Option<GitHubSourceRecord> {
        let state = lock_recover(&self.state);
        state.github_sources.get(source_id).cloned()
    }

    /// 取消登记 GitHub 源：只删全局登记文件与内存快照，不动远程仓库与本地缓存。
    pub fn remove_github_source(&self, source_id: &SourceId) -> anyhow::Result<bool> {
        if !source_id.is_github() {
            return Err(CogxError::invalid_argument(format!(
                "source is not a github source: {source_id}"
            ))
            .into());
        }
        let mut state = lock_recover(&self.state);
        let path = self.file_path(source_id);
        let file_removed = match fs::remove_file(&path) {
            Ok(()) => true,
            Err(error) if error.kind() == ErrorKind::NotFound => false,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to remove source record: {error}"
                ))
                .into());
            }
        };
        let memory_removed = state.github_sources.remove(source_id).is_some();
        Ok(file_removed || memory_removed)
    }

    /// 新增或更新 GitHub 源登记并原子写盘。
    pub fn save_github_source(
        &self,
        source_id: &SourceId,
        record: &GitHubSourceRecord,
    ) -> anyhow::Result<()> {
        if !source_id.is_github() {
            return Err(CogxError::invalid_argument(format!(
                "source is not a github source: {source_id}"
            ))
            .into());
        }
        let mut state = lock_recover(&self.state);
        if let Err(error) = fs::create_dir_all(&self.root) {
            return Err(
                CogxError::internal(format!("failed to create source directory: {error}")).into(),
            );
        }
        write_json_atomic(&self.file_path(source_id), record)?;
        state
            .github_sources
            .insert(source_id.clone(), record.clone());
        Ok(())
    }

    /// GitHub 源插件本地安装根目录：`~/.cogx_global/cache/plugin_sources/<source_id>/`。
    pub fn github_plugin_install_root(&self, source_id: &SourceId) -> anyhow::Result<PathBuf> {
        if !source_id.is_github() {
            return Err(CogxError::invalid_argument(format!(
                "source is not a github source: {source_id}"
            ))
            .into());
        }
        let global_root = self
            .root
            .parent()
            .map(|path| path.to_path_buf())
            .unwrap_or_else(|| self.root.clone());
        Ok(global_root
            .join("cache")
            .join("plugin_sources")
            .join(source_id.as_str()))
    }

    /// 列出条目数大于 0 但快照缺少条目明细的 GitHub 源，供宿主拉取远程清单补齐。
    pub fn github_sources_missing_entries(&self) -> Vec<(SourceId, String)> {
        let state = lock_recover(&self.state);
        let mut items: Vec<(SourceId, String)> = Vec::new();
        for (source_id, record) in &state.github_sources {
            if record.entry_count > 0 && record.entries.is_empty() {
                items.push((source_id.clone(), record.repo.clone()));
            }
        }
        items
    }

    /// 列出已登记 GitHub 源中已下载插件代码的安装根目录，供工作区运行时扫描。
    pub fn github_install_roots(&self) -> Vec<(SourceId, PathBuf)> {
        let source_ids: Vec<SourceId> = {
            let state = lock_recover(&self.state);
            state.github_sources.keys().cloned().collect()
        };
        let mut roots: Vec<(SourceId, PathBuf)> = Vec::new();
        for source_id in source_ids {
            let Ok(directory) = self.github_plugin_install_root(&source_id) else {
                continue;
            };
            if directory.is_dir() {
                roots.push((source_id, directory));
            }
        }
        roots
    }

    /// 列出当前可用的挂载源标识与目录路径；只读内存登记，不重新扫描插件。
    pub fn roots(&self) -> Vec<(SourceId, PathBuf)> {
        let state = lock_recover(&self.state);
        let mut roots: Vec<(SourceId, PathBuf)> = Vec::new();
        for (source_id, file) in &state.sources {
            let directory = PathBuf::from(&file.path);
            if directory.is_dir() {
                roots.push((source_id.clone(), directory));
            }
        }
        roots
    }

    /// 登记本地目录为挂载源：扫描目录并原子写盘，重复登记同一路径会刷新扫描结果并保留已有名称。
    pub fn register(&self, directory: &Path, now_ms: i64) -> anyhow::Result<MountSourceView> {
        self.register_with_title(directory, None, now_ms)
    }

    /// 登记本地目录为挂载源并在首次登记时设置不可变名称；重复登记忽略新名称。
    pub fn register_with_title(
        &self,
        directory: &Path,
        title: Option<&str>,
        now_ms: i64,
    ) -> anyhow::Result<MountSourceView> {
        let requested_title = title.map(str::trim).unwrap_or("");
        if requested_title.chars().count() > MOUNT_SOURCE_TITLE_MAX_CHARS {
            return Err(CogxError::invalid_argument("mount source title is too long").into());
        }
        let canonical = validate_mount_directory(directory)?;
        let path_text = path_to_text(&canonical)?;
        let source_id = resolve_mount_source_id(&canonical, &path_text)?;
        let snapshot = scan_mount_directory(&canonical, &source_id)?;
        let mut state = lock_recover(&self.state);
        let default_title = default_mount_title(&path_text, &source_id);
        let (created_at, title) = match state.sources.get(&source_id) {
            Some(existing) => {
                if existing.path != path_text {
                    return Err(CogxError::internal(format!(
                        "mount source hash collision: {source_id}"
                    ))
                    .into());
                }
                let title = if existing.title.trim().is_empty() {
                    default_title
                } else {
                    existing.title.trim().to_string()
                };
                (existing.created_at, title)
            }
            None => (
                now_ms,
                if requested_title.is_empty() {
                    default_title
                } else {
                    requested_title.to_string()
                },
            ),
        };
        let file = MountSourceFile {
            title: title.clone(),
            path: path_text.clone(),
            created_at,
            updated_at: now_ms,
            plugins: snapshot.plugins.clone(),
            themes: snapshot.themes.clone(),
            uis: snapshot.uis.clone(),
        };
        self.persist(&source_id, &file)?;
        state.sources.insert(source_id.clone(), file);
        Ok(MountSourceView {
            source_id,
            title,
            path: path_text,
            available: true,
            plugins: snapshot.plugins,
            themes: snapshot.themes,
            uis: snapshot.uis,
            created_at,
            updated_at: now_ms,
        })
    }

    /// 重新扫描已登记的挂载源；目录不可用时返回 NOT_FOUND。
    pub fn rescan(&self, source_id: &SourceId, now_ms: i64) -> anyhow::Result<MountSourceView> {
        require_mount_source(source_id)?;
        let mut state = lock_recover(&self.state);
        let Some(existing) = state.sources.get(source_id).cloned() else {
            return Err(
                CogxError::not_found(format!("mount source not found: {source_id}")).into(),
            );
        };
        let directory = PathBuf::from(&existing.path);
        let metadata = fs::metadata(&directory).map_err(|error| {
            CogxError::not_found(format!(
                "mount source directory is unavailable: {} ({error})",
                existing.path
            ))
        })?;
        if !metadata.is_dir() {
            return Err(CogxError::not_found(format!(
                "mount source path is not a directory: {}",
                existing.path
            ))
            .into());
        }
        let canonical = fs::canonicalize(&directory).map_err(|error| {
            CogxError::not_found(format!(
                "mount source directory is unavailable: {} ({error})",
                existing.path
            ))
        })?;
        let snapshot = scan_mount_directory(&canonical, source_id)?;
        let title = mount_title_or_default(&existing.title, &existing.path, source_id);
        let file = MountSourceFile {
            title: title.clone(),
            path: existing.path.clone(),
            created_at: existing.created_at,
            updated_at: now_ms,
            plugins: snapshot.plugins.clone(),
            themes: snapshot.themes.clone(),
            uis: snapshot.uis.clone(),
        };
        self.persist(source_id, &file)?;
        state.sources.insert(source_id.clone(), file);
        Ok(MountSourceView {
            source_id: source_id.clone(),
            title,
            path: existing.path,
            available: true,
            plugins: snapshot.plugins,
            themes: snapshot.themes,
            uis: snapshot.uis,
            created_at: existing.created_at,
            updated_at: now_ms,
        })
    }

    /// 修改挂载源名称并落盘；只改登记文件中的 title，不动目录与扫描时间。
    pub fn rename(&self, source_id: &SourceId, title: &str) -> anyhow::Result<MountSourceView> {
        require_mount_source(source_id)?;
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(CogxError::invalid_argument("mount source title must not be empty").into());
        }
        if trimmed.chars().count() > MOUNT_SOURCE_TITLE_MAX_CHARS {
            return Err(CogxError::invalid_argument("mount source title is too long").into());
        }
        let existing = {
            let state = lock_recover(&self.state);
            match state.sources.get(source_id) {
                Some(file) => file.clone(),
                None => {
                    return Err(CogxError::not_found(format!(
                        "mount source not found: {source_id}"
                    ))
                    .into());
                }
            }
        };
        let mut next = existing;
        next.title = trimmed.to_string();
        self.persist(source_id, &next)?;
        {
            let mut state = lock_recover(&self.state);
            state.sources.insert(source_id.clone(), next.clone());
        }
        Ok(build_source_view(source_id, &next))
    }

    /// 移除挂载源登记：只删全局登记文件，不触碰挂载目录与工作区插件数据。
    pub fn remove(&self, source_id: &SourceId) -> anyhow::Result<bool> {
        require_mount_source(source_id)?;
        let mut state = lock_recover(&self.state);
        let path = self.file_path(source_id);
        let file_removed = match fs::remove_file(&path) {
            Ok(()) => true,
            Err(error) if error.kind() == ErrorKind::NotFound => false,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to remove source record: {error}"
                ))
                .into());
            }
        };
        let memory_removed = state.sources.remove(source_id).is_some();
        Ok(file_removed || memory_removed)
    }

    /// 列出全部挂载源：目录可用时实时扫描插件、主题与 UI，不可用时保留上次结果。
    pub fn list(&self) -> Vec<MountSourceView> {
        let records: Vec<(SourceId, MountSourceFile)> = {
            let state = lock_recover(&self.state);
            let mut items: Vec<(SourceId, MountSourceFile)> = Vec::new();
            for (source_id, file) in &state.sources {
                items.push((source_id.clone(), file.clone()));
            }
            items
        };
        let mut views: Vec<MountSourceView> = Vec::new();
        for (source_id, file) in records {
            views.push(build_source_view(&source_id, &file));
        }
        views.sort_by(|left, right| left.source_id.as_str().cmp(right.source_id.as_str()));
        views
    }

    /// 返回全部登记挂载源及其目录，供工作区运行时原路径扫描。
    pub fn scan_entries(&self) -> Vec<(SourceId, PathBuf)> {
        let state = lock_recover(&self.state);
        let mut entries: Vec<(SourceId, PathBuf)> = Vec::new();
        for (source_id, file) in &state.sources {
            entries.push((source_id.clone(), PathBuf::from(&file.path)));
        }
        entries.sort_by(|left, right| left.0.cmp(&right.0));
        entries
    }

    // 落盘到 `sources/<source_id>.json`。
    fn persist(&self, source_id: &SourceId, file: &MountSourceFile) -> anyhow::Result<()> {
        if let Err(error) = fs::create_dir_all(&self.root) {
            return Err(
                CogxError::internal(format!("failed to create source directory: {error}")).into(),
            );
        }
        write_json_atomic(&self.file_path(source_id), file)
    }

    // 登记文件路径。
    fn file_path(&self, source_id: &SourceId) -> PathBuf {
        self.root.join(format!("{}.json", source_id.as_str()))
    }
}

/// 由本地目录计算挂载源标识：优先使用目录清单，清单缺失时写入新标识，不可写时退回路径哈希。
pub fn mount_source_id_for(directory: &Path) -> anyhow::Result<SourceId> {
    let canonical = validate_mount_directory(directory)?;
    let path_text = path_to_text(&canonical)?;
    resolve_mount_source_id(&canonical, &path_text)
}

// 校验挂载目录存在且为目录；输入符号链接会解析成真实目录后再登记。
fn validate_mount_directory(directory: &Path) -> anyhow::Result<PathBuf> {
    if directory.as_os_str().is_empty() {
        return Err(CogxError::invalid_argument("mount directory must not be empty").into());
    }
    let metadata = fs::metadata(directory).map_err(|error| {
        CogxError::not_found(format!(
            "mount directory is unavailable: {} ({error})",
            directory.display()
        ))
    })?;
    if !metadata.is_dir() {
        return Err(CogxError::invalid_argument(format!(
            "mount path is not a directory: {}",
            directory.display()
        ))
        .into());
    }
    let canonical = fs::canonicalize(directory).map_err(|error| {
        CogxError::not_found(format!(
            "mount directory is unavailable: {} ({error})",
            directory.display()
        ))
    })?;
    let link_metadata = fs::symlink_metadata(&canonical).map_err(|error| {
        CogxError::not_found(format!(
            "mount directory is unavailable: {} ({error})",
            canonical.display()
        ))
    })?;
    if link_metadata.file_type().is_symlink() || !link_metadata.is_dir() {
        return Err(CogxError::invalid_argument("mount directory must be a real directory").into());
    }
    Ok(canonical)
}

// 校验来源标识必须是挂载源。
fn require_mount_source(source_id: &SourceId) -> anyhow::Result<()> {
    if !source_id.is_mount() {
        return Err(CogxError::invalid_argument(format!(
            "source is not a mount source: {source_id}"
        ))
        .into());
    }
    Ok(())
}

// 由登记记录构建视图：目录可用时实时扫描，不可用或扫描失败时保留上次快照。
fn build_source_view(source_id: &SourceId, file: &MountSourceFile) -> MountSourceView {
    let directory = PathBuf::from(&file.path);
    let available = directory.is_dir();
    let snapshot: MountScanSnapshot = if available {
        match scan_mount_directory(&directory, source_id) {
            Ok(value) => value,
            Err(_) => MountScanSnapshot {
                plugins: file.plugins.clone(),
                themes: file.themes.clone(),
                uis: file.uis.clone(),
            },
        }
    } else {
        MountScanSnapshot {
            plugins: file.plugins.clone(),
            themes: file.themes.clone(),
            uis: file.uis.clone(),
        }
    };
    MountSourceView {
        source_id: source_id.clone(),
        title: mount_title_or_default(&file.title, &file.path, source_id),
        path: file.path.clone(),
        available,
        plugins: snapshot.plugins,
        themes: snapshot.themes,
        uis: snapshot.uis,
        created_at: file.created_at,
        updated_at: file.updated_at,
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
