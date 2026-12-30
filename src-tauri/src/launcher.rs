//! 启动器服务：合并内置项、系统扫描项与用户覆盖配置，落盘到 `~/.cogx_global/launchers.json`。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use cogx_core::CogxError;
use cogx_core::contract::host_api::{LauncherAddParams, LauncherUpdateParams};
use cogx_core::contract::{LauncherSource, LauncherView};
use cogx_core::file::{load_json_or_default, write_json_atomic};
use cogx_core::lock_recover;
use serde::{Deserialize, Serialize};

/// 单个启动器的用户覆盖字段：未设置表示沿用扫描或内置默认值。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LauncherOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    args: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    open_directory: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    open_files: Option<Vec<String>>,
}

impl LauncherOverride {
    // 判断本次更新是否至少带一个字段。
    fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.icon.is_none()
            && self.args.is_none()
            && self.open_directory.is_none()
            && self.open_files.is_none()
    }
}

/// 启动器落盘数据：手动添加项、覆盖配置与隐藏的扫描项。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LauncherStoreData {
    #[serde(default)]
    custom: Vec<LauncherView>,
    #[serde(default)]
    overrides: BTreeMap<String, LauncherOverride>,
    #[serde(default)]
    hidden: Vec<String>,
}

/// 启动器服务：管理覆盖配置、扫描缓存与增删改查。
pub struct LauncherService {
    path: PathBuf,
    data: Mutex<LauncherStoreData>,
    scan_cache: Mutex<Option<Vec<LauncherView>>>,
    load_warning: Option<String>,
}

impl LauncherService {
    /// 从磁盘加载启动器配置；文件缺失按空配置处理，损坏时回退默认并保留警告。
    pub fn load(path: PathBuf) -> Self {
        let (data, load_warning) =
            load_json_or_default::<LauncherStoreData>(&path, "launcher store");
        Self {
            path,
            data: Mutex::new(data),
            scan_cache: Mutex::new(None),
            load_warning,
        }
    }

    /// 加载阶段的警告文本，供服务启动时记日志。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 列出全部启动器：内置项、缓存的系统扫描项与手动项，叠加用户覆盖并过滤隐藏项。
    pub fn list(&self, scan_enabled: bool) -> Vec<LauncherView> {
        let scanned = self.scanned(scan_enabled, false);
        self.merged(&scanned)
    }

    /// 强制重新扫描系统应用并返回合并后的列表。
    pub fn rescan(&self, scan_enabled: bool) -> Vec<LauncherView> {
        let scanned = self.scanned(scan_enabled, true);
        self.merged(&scanned)
    }

    /// 按标识查找单个启动器；本地标识（内置或手动）不会触发系统扫描。
    pub fn find(&self, launcher_id: &str, scan_enabled: bool) -> Option<LauncherView> {
        let needs_scan = scan_enabled && launcher_id.starts_with("scan.");
        let scanned = if needs_scan {
            self.scanned(true, false)
        } else {
            Vec::new()
        };
        let data = lock_recover(&self.data);
        let bases = crate::platform::launcher::builtin_launchers()
            .into_iter()
            .chain(data.custom.iter().cloned())
            .chain(scanned);
        for base in bases {
            if base.launcher_id != launcher_id {
                continue;
            }
            if data.hidden.contains(&base.launcher_id) {
                return None;
            }
            let mut view = base;
            if let Some(patch) = data.overrides.get(&view.launcher_id) {
                apply_override(&mut view, patch);
            }
            return Some(view);
        }
        None
    }

    /// 手动添加启动器：解析路径信息并写入自定义列表；同目标已存在时拒绝。
    pub fn add(
        &self,
        params: &LauncherAddParams,
        scan_enabled: bool,
    ) -> anyhow::Result<LauncherView> {
        let record =
            crate::platform::launcher::resolve_manual(&params.path, params.name.as_deref())?;
        let key = crate::platform::launcher::normalize_target_key(&record.target);
        for existing in self.list(scan_enabled) {
            if crate::platform::launcher::normalize_target_key(&existing.target) == key {
                return Err(CogxError::invalid_argument(format!(
                    "launcher already exists: {}",
                    existing.name
                ))
                .into());
            }
        }
        let mut data = lock_recover(&self.data);
        data.custom.push(record.clone());
        self.persist(&data)?;
        Ok(record)
    }

    /// 合并更新启动器名称、图标、参数与能力；只写入用户覆盖配置。
    pub fn update(
        &self,
        params: &LauncherUpdateParams,
        scan_enabled: bool,
    ) -> anyhow::Result<LauncherView> {
        let Some(mut view) = self
            .list(scan_enabled)
            .into_iter()
            .find(|item| item.launcher_id == params.launcher_id)
        else {
            return Err(CogxError::not_found(format!(
                "launcher not found: {}",
                params.launcher_id
            ))
            .into());
        };
        let mut patch = LauncherOverride::default();
        if let Some(name) = &params.name {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err(CogxError::invalid_argument("launcher name must not be empty").into());
            }
            patch.name = Some(trimmed.to_string());
        }
        if let Some(icon) = &params.icon {
            patch.icon = Some(icon.trim().to_string());
        }
        if let Some(args) = &params.args {
            patch.args = Some(args.trim().to_string());
        }
        if let Some(value) = params.open_directory {
            patch.open_directory = Some(value);
        }
        if let Some(values) = &params.open_files {
            patch.open_files = Some(normalize_extensions(values));
        }
        if patch.is_empty() {
            return Err(CogxError::invalid_argument(
                "launcher.update requires at least one field to update",
            )
            .into());
        }
        let mut data = lock_recover(&self.data);
        {
            let entry = data
                .overrides
                .entry(params.launcher_id.clone())
                .or_default();
            merge_override(entry, patch);
        }
        self.persist(&data)?;
        if let Some(merged_patch) = data.overrides.get(&params.launcher_id) {
            apply_override(&mut view, merged_patch);
        }
        Ok(view)
    }

    /// 删除启动器：手动项从自定义列表移除，扫描项加入隐藏列表，内置项拒绝删除。
    pub fn delete(&self, launcher_id: &str, scan_enabled: bool) -> anyhow::Result<bool> {
        let Some(view) = self
            .list(scan_enabled)
            .into_iter()
            .find(|item| item.launcher_id == launcher_id)
        else {
            return Ok(false);
        };
        if view.source == LauncherSource::Builtin {
            return Err(CogxError::invalid_argument("builtin launcher cannot be deleted").into());
        }
        let mut data = lock_recover(&self.data);
        if view.source == LauncherSource::Manual {
            data.custom.retain(|item| item.launcher_id != launcher_id);
        } else if !data.hidden.iter().any(|item| item == launcher_id) {
            data.hidden.push(launcher_id.to_string());
        }
        data.overrides.remove(launcher_id);
        self.persist(&data)?;
        Ok(true)
    }

    // 获取系统扫描结果：优先读缓存，强制刷新或缓存为空时调用平台扫描。
    fn scanned(&self, enabled: bool, force: bool) -> Vec<LauncherView> {
        if !enabled {
            return Vec::new();
        }
        if !force {
            let guard = lock_recover(&self.scan_cache);
            if let Some(cached) = guard.as_ref() {
                return cached.clone();
            }
        }
        let scanned = crate::platform::launcher::scan_system();
        let mut guard = lock_recover(&self.scan_cache);
        *guard = Some(scanned.clone());
        scanned
    }

    // 合并内置、扫描与手动项，应用覆盖并过滤隐藏项。
    fn merged(&self, scanned: &[LauncherView]) -> Vec<LauncherView> {
        let data = lock_recover(&self.data);
        let mut result: Vec<LauncherView> = Vec::new();
        let bases = crate::platform::launcher::builtin_launchers()
            .into_iter()
            .chain(scanned.iter().cloned())
            .chain(data.custom.iter().cloned());
        for base in bases {
            if data.hidden.contains(&base.launcher_id) {
                continue;
            }
            let mut view = base;
            if let Some(patch) = data.overrides.get(&view.launcher_id) {
                apply_override(&mut view, patch);
            }
            result.push(view);
        }
        result
    }

    // 原子写回启动器配置文件，目录不存在时先创建。
    fn persist(&self, data: &LauncherStoreData) -> anyhow::Result<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            cogx_fs::create_dir_all(parent)?;
        }
        write_json_atomic(&self.path, data)?;
        Ok(())
    }
}

// 把新补丁合并进已有覆盖：只有本次传入的字段才更新。
fn merge_override(target: &mut LauncherOverride, patch: LauncherOverride) {
    if patch.name.is_some() {
        target.name = patch.name;
    }
    if patch.icon.is_some() {
        target.icon = patch.icon;
    }
    if patch.args.is_some() {
        target.args = patch.args;
    }
    if patch.open_directory.is_some() {
        target.open_directory = patch.open_directory;
    }
    if let Some(values) = patch.open_files {
        target.open_files = Some(normalize_extensions(&values));
    }
}

// 把覆盖字段应用到启动器视图。
fn apply_override(view: &mut LauncherView, patch: &LauncherOverride) {
    if let Some(name) = &patch.name {
        view.name = name.clone();
    }
    if let Some(icon) = &patch.icon {
        let trimmed = icon.trim();
        view.icon = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    if let Some(args) = &patch.args {
        view.args = args.clone();
    }
    if let Some(value) = patch.open_directory {
        view.open_directory = value;
    }
    if let Some(values) = &patch.open_files {
        view.open_files = normalize_extensions(values);
    }
}

// 规范化可打开文件后缀：小写、补前导点、去重；出现 `*` 时只保留通配。
fn normalize_extensions(values: &[String]) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for raw in values {
        let trimmed = raw.trim().to_lowercase();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "*" || trimmed == ".*" {
            return vec!["*".to_string()];
        }
        let with_dot = if trimmed.starts_with('.') {
            trimmed
        } else {
            format!(".{trimmed}")
        };
        if !result.contains(&with_dot) {
            result.push(with_dot);
        }
    }
    result
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::LauncherOverride;
    use super::apply_override;
    use super::merge_override;
    use super::normalize_extensions;
    use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};

    // 覆盖：后缀规范化补点、去重，`*` 归为通配。
    #[test]
    fn normalizes_open_file_extensions() {
        assert_eq!(
            normalize_extensions(&["HTML".to_string(), ".md".to_string(), "html".to_string()]),
            vec![".html".to_string(), ".md".to_string()]
        );
        assert_eq!(
            normalize_extensions(&[".pdf".to_string(), "*".to_string()]),
            vec!["*".to_string()]
        );
        assert!(normalize_extensions(&[" ".to_string()]).is_empty());
    }

    // 覆盖：覆盖字段按传入项合并并应用到视图，空图标清空原有图标。
    #[test]
    fn merges_and_applies_launcher_override() {
        let mut target = LauncherOverride::default();
        merge_override(
            &mut target,
            LauncherOverride {
                name: Some("新名字".to_string()),
                open_files: Some(vec!["HTML".to_string()]),
                ..Default::default()
            },
        );
        merge_override(
            &mut target,
            LauncherOverride {
                icon: Some("  ".to_string()),
                ..Default::default()
            },
        );
        assert_eq!(target.name.as_deref(), Some("新名字"));
        assert_eq!(target.open_files, Some(vec![".html".to_string()]));
        let mut view = LauncherView {
            launcher_id: "manual.demo".to_string(),
            name: "旧名字".to_string(),
            icon: Some("/tmp/icon.png".to_string()),
            target: "/tmp/demo".to_string(),
            args: String::new(),
            source: LauncherSource::Manual,
            kind: LauncherKind::Exe,
            open_directory: false,
            open_files: Vec::new(),
            publisher: None,
            version: None,
            install_dir: None,
        };
        apply_override(&mut view, &target);
        assert_eq!(view.name, "新名字");
        assert_eq!(view.open_files, vec![".html".to_string()]);
        assert!(view.icon.is_none());
    }
}
