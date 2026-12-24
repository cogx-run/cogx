use cogx_fs as fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::PluginMeta;
use crate::contract::PluginName;
use crate::contract::PluginReadme;
use crate::contract::SourceId;
use crate::error::CogxError;
use crate::file::is_hidden_name;

pub mod backup;
pub mod clean;
pub mod clone;
pub mod config;
pub mod icon;
pub mod meta;
pub mod store;

/// 扫描深度：根目录为第 0 层，最多向下 1 级（常见多插件包如 `zip/plugin/index.html`）。
pub const MAX_SCAN_DEPTH: u8 = 1;

/// 注入脚本与 API 的保留路径，插件目录里不允许出现同名项。
pub const RESERVED_API_SEGMENT: &str = "__plugin_api";

/// 内置注入包目录前缀；插件扫描器显式跳过，避免把注入包当作插件。
pub const INJECT_PACKAGE_PREFIX: &str = "_inject";

/// 判断目录名是否属于内置注入包前缀。
pub fn is_inject_package_name(name: &str) -> bool {
    name.starts_with(INJECT_PACKAGE_PREFIX)
}

/// 扫描到的本地插件：目录名就是插件名（带来源前缀的根目录会解析出 source），元数据只从 index.html 解析。
#[derive(Debug, Clone, PartialEq)]
pub struct ScannedPlugin {
    /// 目录名携带的来源标识；本地与挂载目录为空，由调用方按扫描根决定来源。
    pub source: Option<SourceId>,
    /// 插件名（即目录名去掉来源前缀后的部分）。
    pub plugin_name: PluginName,
    /// 插件根目录的真实路径。
    pub directory: PathBuf,
    /// 从 `index.html` 解析并合并降级后的元数据。
    pub meta: PluginMeta,
    /// 从 `index.html` 解析到的插件说明书；未声明时为空。
    pub readme: Option<PluginReadme>,
}

/// 目录名解析方式：裸插件名用于工作区与挂载源，带来源前缀用于内置与全局目录。
#[derive(Clone, Copy)]
enum ScanNameMode<'a> {
    Bare,
    Prefixed(Option<&'a SourceId>),
}

/// 扫描根目录及其下一级，返回含 `index.html` 且目录名合规的插件。
///
/// 规则：
/// - 目录名即插件名，不合规直接忽略；
/// - 目录内出现 `__plugin_api` 项时整目录拒绝；
/// - 含 `index.html` 的目录视为插件根，不再继续向下扫描；
/// - 同名插件只保留先扫描到的那个。
pub fn scan_plugins(root: &Path) -> anyhow::Result<Vec<ScannedPlugin>> {
    scan_with_mode(root, ScanNameMode::Bare)
}

/// 扫描带完整来源前缀的插件根目录；目录名必须是 `<source>.<plugin-name>`，没有来源前缀一律忽略。
pub fn scan_prefixed_plugins(
    root: &Path,
    expected_source: Option<&SourceId>,
) -> anyhow::Result<Vec<ScannedPlugin>> {
    scan_with_mode(root, ScanNameMode::Prefixed(expected_source))
}

// 按指定目录名解析方式扫描插件根目录。
fn scan_with_mode(root: &Path, mode: ScanNameMode<'_>) -> anyhow::Result<Vec<ScannedPlugin>> {
    let root_metadata = match fs::symlink_metadata(root) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to inspect plugin scan root {}: {error}",
                root.display()
            ))
            .into());
        }
    };
    // 插件只识别真实目录与真实源文件，符号链接一律拒绝。
    if root_metadata.file_type().is_symlink() {
        return Err(CogxError::invalid_argument(format!(
            "plugin scan root must not be a symlink: {}",
            root.display()
        ))
        .into());
    }
    if !root_metadata.is_dir() {
        return Err(CogxError::invalid_argument(format!(
            "plugin scan root is not a directory: {}",
            root.display()
        ))
        .into());
    }
    let mut found: Vec<ScannedPlugin> = Vec::new();
    // 第 0 层：根目录本身（裸名模式才允许根目录就是插件）。
    if matches!(mode, ScanNameMode::Bare) && has_index_entry(root) {
        try_push_plugin(root, mode, &mut found);
        found.sort_by(|left, right| left.plugin_name.cmp(&right.plugin_name));
        return Ok(found);
    }
    // 按层向下扫描，保证浅层同名插件优先保留。
    let mut current: Vec<PathBuf> = vec![root.to_path_buf()];
    for depth in 1..=MAX_SCAN_DEPTH {
        let mut next: Vec<PathBuf> = Vec::new();
        for directory in &current {
            let children = child_directories(directory);
            for child in children {
                if has_index_entry(&child) {
                    try_push_plugin(&child, mode, &mut found);
                    continue;
                }
                if depth < MAX_SCAN_DEPTH {
                    next.push(child);
                }
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    found.sort_by(|left, right| left.plugin_name.cmp(&right.plugin_name));
    Ok(found)
}

/// 列出目录下的真实子目录：跳过隐藏目录与符号链接，并按路径排序保证扫描顺序稳定。
pub(crate) fn child_directories(directory: &Path) -> Vec<PathBuf> {
    let entries = match fs::read_dir(directory) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let mut child_dirs: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let file_type = match entry.file_type() {
            Ok(value) => value,
            Err(_) => continue,
        };
        // 符号链接不参与扫描，避免绕出扫描根或形成回环。
        if !file_type.is_dir() {
            continue;
        }
        let file_name = entry.file_name();
        let name = match file_name.to_str() {
            Some(value) => value,
            None => continue,
        };
        // 隐藏目录与 `_inject*` 注入包目录不参与插件扫描，也不向下钻取。
        if is_hidden_name(name) || is_inject_package_name(name) {
            continue;
        }
        child_dirs.push(entry.path());
    }
    child_dirs.sort();
    child_dirs
}

// 校验目录名与保留路径后读取 `index.html` 生成有效插件；同名插件只保留先到者。
fn try_push_plugin(directory: &Path, mode: ScanNameMode<'_>, found: &mut Vec<ScannedPlugin>) {
    // 保留路径 __plugin_api 出现在插件目录里时整目录拒绝。
    if has_reserved_entry(directory) {
        return;
    }
    let file_name = match directory.file_name() {
        Some(value) => value,
        None => return,
    };
    let name = match file_name.to_str() {
        Some(value) => value,
        None => return,
    };
    let (source, plugin_name) = match parse_scan_name(name, mode) {
        Some(value) => value,
        None => return,
    };
    for existing in found.iter() {
        if existing.plugin_name == plugin_name && existing.source == source {
            return;
        }
    }
    let index_path = directory.join("index.html");
    let bytes = fs::read(&index_path).unwrap_or_default();
    let meta = meta::parse_index_meta(&plugin_name, &bytes);
    let readme = meta::parse_index_readme(&bytes);
    found.push(ScannedPlugin {
        source,
        plugin_name,
        directory: directory.to_path_buf(),
        meta,
        readme,
    });
}

// 按扫描模式解析目录名：裸名模式只接受无点插件名；带前缀模式必须解析出合法来源。
fn parse_scan_name(name: &str, mode: ScanNameMode<'_>) -> Option<(Option<SourceId>, PluginName)> {
    match mode {
        ScanNameMode::Bare => {
            let plugin_name = PluginName::parse(name).ok()?;
            Some((None, plugin_name))
        }
        ScanNameMode::Prefixed(expected_source) => {
            let (source_text, name_text) = name.split_once('.')?;
            if name_text.contains('.') {
                return None;
            }
            let source = SourceId::parse(source_text).ok()?;
            if let Some(expected) = expected_source
                && &source != expected
            {
                return None;
            }
            let plugin_name = PluginName::parse(name_text).ok()?;
            Some((Some(source), plugin_name))
        }
    }
}

/// 只认普通文件形态的 `index.html`，目录或符号链接都不算入口文件。
pub fn has_index_entry(directory: &Path) -> bool {
    match fs::symlink_metadata(directory.join("index.html")) {
        Ok(metadata) => metadata.file_type().is_file(),
        Err(_) => false,
    }
}

/// 判断目录内是否存在保留段 `__plugin_api`；目录扫描与 HTTP 路由共用。
pub fn has_reserved_entry(directory: &Path) -> bool {
    fs::symlink_metadata(directory.join(RESERVED_API_SEGMENT)).is_ok()
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::ScannedPlugin;
    use super::scan_plugins;
    use crate::test_support::create_temp_root;
    use cogx_fs as fs;
    use std::path::PathBuf;

    // 在临时目录写入最小 index.html，构造一个合法插件目录。
    fn write_index(directory: &PathBuf) -> anyhow::Result<()> {
        fs::create_dir_all(directory)?;
        fs::write(directory.join("index.html"), "<html></html>")?;
        Ok(())
    }

    // 执行扫描后清理临时目录，避免测试残留。
    fn scan_and_cleanup(root: &PathBuf) -> anyhow::Result<Vec<ScannedPlugin>> {
        let result = scan_plugins(root);
        let _ = fs::remove_dir_all(root);
        result
    }

    // 覆盖：只识别根目录下一级的插件，更深、非法名、含保留项与无入口目录被忽略。
    #[test]
    fn scan_accepts_depth_one_and_ignores_deeper_invalid_and_reserved() -> anyhow::Result<()> {
        let root = create_temp_root("scan")?;

        // 一级子目录的合法插件
        let alpha = root.join("alpha");
        write_index(&alpha)?;

        // 二级子目录超出扫描范围
        write_index(&root.join("group").join("beta"))?;
        // 三级子目录同样忽略
        write_index(&root.join("group").join("deep").join("gamma"))?;

        // 非法目录名直接忽略
        write_index(&root.join("Bad_Name"))?;

        // 目录内含保留项 __plugin_api，整目录拒绝
        let reserved = root.join("reserved");
        write_index(&reserved)?;
        fs::create_dir_all(reserved.join("__plugin_api"))?;
        fs::write(reserved.join("__plugin_api").join("secret.txt"), "nope")?;

        // 没有 index.html 的目录不是插件
        fs::create_dir_all(root.join("plain"))?;
        fs::write(root.join("plain").join("readme.txt"), "text")?;

        let plugins = scan_and_cleanup(&root)?;
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].plugin_name.as_str(), "alpha");
        assert_eq!(plugins[0].directory, alpha);
        Ok(())
    }

    // 覆盖：一级插件被识别时，外层目录下的二级同名目录不会被扫描成第二个插件。
    #[test]
    fn scan_ignores_nested_duplicate_at_depth_two() -> anyhow::Result<()> {
        let root = create_temp_root("duplicate")?;
        let shallow = root.join("pet");
        write_index(&shallow)?;
        // 二级目录同名，超出扫描深度直接忽略
        write_index(&root.join("group").join("pet"))?;

        let plugins = scan_and_cleanup(&root)?;
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].plugin_name.as_str(), "pet");
        assert_eq!(plugins[0].directory, shallow);
        Ok(())
    }

    // 覆盖：扫描根不存在时返回空列表而不是报错。
    #[test]
    fn scan_missing_root_returns_empty() -> anyhow::Result<()> {
        let root = create_temp_root("missing")?;
        let missing = root.join("not-exists");
        let plugins = scan_and_cleanup(&missing)?;
        assert!(plugins.is_empty());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：扫描根是普通文件时报错。
    #[test]
    fn scan_rejects_file_as_root() -> anyhow::Result<()> {
        let root = create_temp_root("file-root")?;
        let file = root.join("root.txt");
        fs::write(&file, "text")?;
        assert!(scan_plugins(&file).is_err());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：名为 index.html 的目录不算入口文件。
    #[test]
    fn scan_ignores_directory_named_index_html() -> anyhow::Result<()> {
        let root = create_temp_root("dir-index")?;
        let broken = root.join("broken");
        fs::create_dir_all(broken.join("index.html"))?;
        let plugins = scan_and_cleanup(&root)?;
        assert!(plugins.is_empty());
        Ok(())
    }

    // 覆盖：符号链接目录不参与扫描，避免绕出根目录或形成回环。
    #[cfg(unix)]
    #[test]
    fn scan_ignores_symlink_directories() -> anyhow::Result<()> {
        let root = create_temp_root("symlink")?;
        let real = root.join("real-plugin");
        write_index(&real)?;
        let scan_root = root.join("scan");
        fs::create_dir_all(&scan_root)?;
        std::os::unix::fs::symlink(&real, scan_root.join("linked"))?;
        let plugins = scan_plugins(&scan_root)?;
        assert!(plugins.is_empty());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：符号链接形态的 index.html 不被识别为插件入口。
    #[cfg(unix)]
    #[test]
    fn scan_ignores_symlink_index_html() -> anyhow::Result<()> {
        let root = create_temp_root("symlink-index")?;
        let target = root.join("outside.html");
        fs::write(&target, "<html></html>")?;
        let plugin = root.join("linked-index");
        fs::create_dir_all(&plugin)?;
        std::os::unix::fs::symlink(&target, plugin.join("index.html"))?;
        let plugins = scan_and_cleanup(&root)?;
        assert!(plugins.is_empty());
        Ok(())
    }

    // 覆盖：扫描根本身是符号链接时直接拒绝。
    #[cfg(unix)]
    #[test]
    fn scan_rejects_symlink_root() -> anyhow::Result<()> {
        let root = create_temp_root("symlink-root")?;
        let real = root.join("real");
        write_index(&real.join("alpha"))?;
        let link = root.join("link");
        std::os::unix::fs::symlink(&real, &link)?;
        assert!(scan_plugins(&link).is_err());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：`_inject*` 注入包目录被显式跳过，不当作插件也不向下扫描其中内容。
    #[test]
    fn scan_skips_inject_package_directories() -> anyhow::Result<()> {
        let root = create_temp_root("inject")?;
        write_index(&root.join("_inject").join("navbar"))?;
        write_index(&root.join("_inject-theme").join("dark"))?;
        write_index(&root.join("alpha"))?;
        let plugins = scan_and_cleanup(&root)?;
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].plugin_name.as_str(), "alpha");
        Ok(())
    }
}
