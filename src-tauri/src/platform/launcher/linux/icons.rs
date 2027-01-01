//! Linux 启动器图标：按 freedesktop Icon Theme 规范沿主题继承链查找 PNG 并缓存。

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use cogx_core::contract::LauncherView;

use super::super::launcher_icon_route;
use super::super::read_text_optional;
use super::push_unique_dir;
use crate::platform::linux_xdg;

/// 启动器图标期望尺寸：在主题目录中优先选择最接近 64px 的 PNG。
const ICON_PREFERRED_SIZE: u32 = 64;

/// 按 freedesktop Icon Theme 规范查找 PNG 图标并缓存，成功时写入宿主图标路由。
pub(crate) fn extract_icons(launchers: &mut [LauncherView], icons_dir: &Path) {
    if cogx_fs::create_dir_all(icons_dir).is_err() {
        return;
    }
    let context = IconLookupContext::from_environment();
    for launcher in launchers.iter_mut() {
        let Some(icon) = launcher.icon.clone() else {
            continue;
        };
        let Some(source) = context.resolve(&icon) else {
            continue;
        };
        let out = icons_dir.join(format!("{}.png", launcher.launcher_id));
        if cogx_fs::copy(&source, &out).is_ok()
            && cogx_fs::metadata(&out)
                .map(|meta| meta.len() > 0)
                .unwrap_or(false)
        {
            launcher.icon = Some(launcher_icon_route(&launcher.launcher_id));
        }
    }
}

/// 图标主题目录索引：保存继承主题与按目录分组的尺寸/上下文。
struct IconThemeIndex {
    inherits: Vec<String>,
    directories: Vec<IconThemeDirectory>,
}

/// 图标主题索引中的单个目录：路径、像素尺寸与用途上下文。
struct IconThemeDirectory {
    path: String,
    size: u32,
    context: String,
}

/// 图标主题查找层：主题名与按优先级排好序的候选目录。
struct IconThemeLayer {
    theme: String,
    directories: Vec<String>,
}

/// 图标查找上下文：图标基础目录、pixmap 后备目录与预构建的主题查找层。
struct IconLookupContext {
    icon_roots: Vec<PathBuf>,
    pixmap_dirs: Vec<PathBuf>,
    layers: Vec<IconThemeLayer>,
}

impl IconLookupContext {
    // 从 XDG 数据目录与当前 GTK 图标主题配置构建查找上下文。
    fn from_environment() -> Self {
        let mut icon_roots: Vec<PathBuf> = Vec::new();
        let mut pixmap_dirs: Vec<PathBuf> = Vec::new();
        if let Some(data_home) = linux_xdg::data_home() {
            push_unique_dir(&mut icon_roots, data_home.join("icons"));
            push_unique_dir(&mut pixmap_dirs, data_home.join("pixmaps"));
        }
        for data_dir in linux_xdg::data_dirs() {
            push_unique_dir(&mut icon_roots, data_dir.join("icons"));
            push_unique_dir(&mut pixmap_dirs, data_dir.join("pixmaps"));
        }
        push_unique_dir(&mut pixmap_dirs, PathBuf::from("/usr/share/pixmaps"));
        let layers = build_theme_layers(&icon_roots, preferred_icon_theme().as_deref());
        Self {
            icon_roots,
            pixmap_dirs,
            layers,
        }
    }

    // 解析图标名对应的 PNG 文件：绝对路径直接判断，图标名按主题继承链查找，最后回退 pixmaps。
    fn resolve(&self, icon: &str) -> Option<PathBuf> {
        let trimmed = icon.trim();
        if trimmed.is_empty() {
            return None;
        }
        let direct = Path::new(trimmed);
        if direct.is_absolute() {
            if direct.is_file() && is_png_path(direct) {
                return Some(direct.to_path_buf());
            }
            return None;
        }
        let name = trimmed.strip_suffix(".png").unwrap_or(trimmed);
        if name.is_empty() {
            return None;
        }
        for layer in &self.layers {
            for directory in &layer.directories {
                for root in &self.icon_roots {
                    let candidate = root
                        .join(&layer.theme)
                        .join(directory)
                        .join(format!("{name}.png"));
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
        for dir in &self.pixmap_dirs {
            let candidate = dir.join(format!("{name}.png"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }
}

// 按继承链构建主题查找层：首选主题 → 其 Inherits 链 → hicolor 兜底，访问集合防止主题环。
fn build_theme_layers(icon_roots: &[PathBuf], preferred: Option<&str>) -> Vec<IconThemeLayer> {
    let mut layers: Vec<IconThemeLayer> = Vec::new();
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut pending: Vec<String> = Vec::new();
    if let Some(theme) = preferred {
        pending.push(theme.to_string());
    }
    while !pending.is_empty() {
        let theme = pending.remove(0);
        if !visited.insert(theme.clone()) {
            continue;
        }
        if let Some(layer) = build_theme_layer(icon_roots, &theme, &mut pending, &visited) {
            layers.push(layer);
        }
    }
    // Icon Theme 规范要求任何主题链最终都回退到 hicolor。
    if !visited.contains("hicolor")
        && let Some(layer) = build_theme_layer(icon_roots, "hicolor", &mut pending, &visited)
    {
        layers.push(layer);
    }
    layers
}

// 构建单个主题查找层：读取索引并追加其 Inherits；主题不存在时返回 None。
fn build_theme_layer(
    icon_roots: &[PathBuf],
    theme: &str,
    pending: &mut Vec<String>,
    visited: &BTreeSet<String>,
) -> Option<IconThemeLayer> {
    match read_theme_index(icon_roots, theme) {
        Some(index) => {
            for inherited in &index.inherits {
                if !visited.contains(inherited) && !pending.iter().any(|item| item == inherited) {
                    pending.push(inherited.clone());
                }
            }
            let mut directories = select_theme_directories(&index);
            if directories.is_empty() {
                directories = default_theme_directories();
            }
            Some(IconThemeLayer {
                theme: theme.to_string(),
                directories,
            })
        }
        None => {
            let theme_exists = icon_roots.iter().any(|root| root.join(theme).is_dir());
            if theme_exists || theme == "hicolor" {
                Some(IconThemeLayer {
                    theme: theme.to_string(),
                    directories: default_theme_directories(),
                })
            } else {
                None
            }
        }
    }
}

// 读取指定主题在所有图标基础目录中的 index.theme 并合并继承列表与目录（同路径目录以高优先级为准）。
fn read_theme_index(icon_roots: &[PathBuf], theme: &str) -> Option<IconThemeIndex> {
    let mut merged: Option<IconThemeIndex> = None;
    for root in icon_roots {
        let path = root.join(theme).join("index.theme");
        let Some(text) = read_text_optional(&path) else {
            continue;
        };
        let parsed = parse_icon_theme_index(&text);
        match &mut merged {
            Some(existing) => {
                for inherited in parsed.inherits {
                    if !existing.inherits.contains(&inherited) {
                        existing.inherits.push(inherited);
                    }
                }
                for directory in parsed.directories {
                    if !existing
                        .directories
                        .iter()
                        .any(|item| item.path == directory.path)
                    {
                        existing.directories.push(directory);
                    }
                }
            }
            None => merged = Some(parsed),
        }
    }
    merged
}

// 解析主题 index.theme：读取 [Icon Theme] 的 Inherits/Directories/ScaledDirectories 与各目录的 Size/Context。
fn parse_icon_theme_index(text: &str) -> IconThemeIndex {
    let mut inherits: Vec<String> = Vec::new();
    let mut directory_names: Vec<String> = Vec::new();
    let mut sizes: BTreeMap<String, u32> = BTreeMap::new();
    let mut contexts: BTreeMap<String, String> = BTreeMap::new();
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].trim().to_string();
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if section == "Icon Theme" {
            match key {
                "Inherits" => inherits = split_semicolon_list(value),
                "Directories" => directory_names = split_semicolon_list(value),
                "ScaledDirectories" => {
                    for dir in split_semicolon_list(value) {
                        if !directory_names.contains(&dir) {
                            directory_names.push(dir);
                        }
                    }
                }
                _ => {}
            }
        } else if !section.is_empty() {
            match key {
                "Size" => {
                    if let Ok(size) = value.parse::<u32>() {
                        sizes.insert(section.clone(), size);
                    }
                }
                "Context" => {
                    contexts.insert(section.clone(), value.to_string());
                }
                _ => {}
            }
        }
    }
    let mut directories: Vec<IconThemeDirectory> = Vec::new();
    for path in directory_names {
        let size = sizes.get(&path).copied().unwrap_or(0);
        let context = contexts.get(&path).cloned().unwrap_or_default();
        directories.push(IconThemeDirectory {
            path,
            size,
            context,
        });
    }
    IconThemeIndex {
        inherits,
        directories,
    }
}

// 拆分分号分隔的主题列表/目录列表，保留原始大小写并过滤空项。
fn split_semicolon_list(value: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    for part in value.split(';') {
        let trimmed = part.trim();
        if !trimmed.is_empty() {
            items.push(trimmed.to_string());
        }
    }
    items
}

// 选出应用图标目录：Context=Applications 或路径以 apps 结尾，按尺寸接近 64px 排序。
fn select_theme_directories(index: &IconThemeIndex) -> Vec<String> {
    let mut selected: Vec<(u32, String)> = Vec::new();
    for directory in &index.directories {
        let is_apps = directory.context.eq_ignore_ascii_case("Applications")
            || directory.path == "apps"
            || directory.path.ends_with("/apps");
        if is_apps {
            selected.push((directory.size, directory.path.clone()));
        }
    }
    selected.sort_by(|left, right| {
        let left_key = (left.0.abs_diff(ICON_PREFERRED_SIZE), left.1.as_str());
        let right_key = (right.0.abs_diff(ICON_PREFERRED_SIZE), right.1.as_str());
        left_key.cmp(&right_key)
    });
    let mut directories: Vec<String> = Vec::new();
    for (_, path) in selected {
        directories.push(path);
    }
    directories
}

// 主题缺少索引文件时的传统应用图标目录顺序。
fn default_theme_directories() -> Vec<String> {
    vec![
        "64x64/apps".to_string(),
        "48x48/apps".to_string(),
        "128x128/apps".to_string(),
        "256x256/apps".to_string(),
        "32x32/apps".to_string(),
    ]
}

// 读取 GTK 设置里的图标主题名（gtk-3.0 / gtk-4.0 的 settings.ini）；未配置返回 None。
fn preferred_icon_theme() -> Option<String> {
    let config_home = linux_xdg::config_home()?;
    for settings_dir in ["gtk-3.0", "gtk-4.0"] {
        let path = config_home.join(settings_dir).join("settings.ini");
        let Some(text) = read_text_optional(&path) else {
            continue;
        };
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
                continue;
            }
            let Some((key, value)) = trimmed.split_once('=') else {
                continue;
            };
            if key.trim() == "gtk-icon-theme-name" {
                let theme = value.trim().trim_matches('"');
                if !theme.is_empty() {
                    return Some(theme.to_string());
                }
            }
        }
    }
    None
}

// 判断路径扩展名是否为 PNG（忽略大小写）。
fn is_png_path(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("png"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::IconLookupContext;
    use super::build_theme_layers;
    use super::parse_icon_theme_index;
    use super::select_theme_directories;

    // 覆盖：解析主题索引的继承列表与目录尺寸，并按与 64px 的接近程度排序候选目录。
    #[test]
    fn parses_icon_theme_index_and_sorts_directories() {
        let text = "[Icon Theme]\nInherits=hicolor\nDirectories=32x32/apps;64x64/apps;256x256/apps;\n[32x32/apps]\nSize=32\nContext=Applications\n[64x64/apps]\nSize=64\nContext=Applications\n[256x256/apps]\nSize=256\nContext=Applications\n";
        let index = parse_icon_theme_index(text);
        assert_eq!(index.inherits, vec!["hicolor".to_string()]);
        let directories = select_theme_directories(&index);
        assert_eq!(directories.first().map(String::as_str), Some("64x64/apps"));
        assert_eq!(directories.last().map(String::as_str), Some("256x256/apps"));
    }

    // 覆盖：按主题继承链在 icons 根目录中定位 PNG，找不到时返回 None。
    #[test]
    fn resolves_icons_through_theme_layers() -> anyhow::Result<()> {
        let root = std::env::temp_dir().join("cogx-linux-icon-lookup-test");
        let _ = cogx_fs::remove_dir_all(&root);
        let theme_dir = root.join("icons/TestTheme");
        cogx_fs::create_dir_all(theme_dir.join("64x64/apps"))?;
        cogx_fs::write(
            theme_dir.join("index.theme"),
            "[Icon Theme]\nDirectories=48x48/apps;64x64/apps;\n[48x48/apps]\nSize=48\nContext=Applications\n[64x64/apps]\nSize=64\nContext=Applications\n",
        )?;
        let icon_path = theme_dir.join("64x64/apps/demo.png");
        cogx_fs::write(&icon_path, b"png")?;
        let roots = vec![root.join("icons")];
        let layers = build_theme_layers(&roots, Some("TestTheme"));
        let context = IconLookupContext {
            icon_roots: roots,
            pixmap_dirs: Vec::new(),
            layers,
        };
        assert_eq!(context.resolve("demo"), Some(icon_path));
        assert_eq!(context.resolve("missing"), None);
        let _ = cogx_fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：没有任何主题索引时仍生成 hicolor 兜底层，且默认目录列表非空。
    #[test]
    fn builds_default_hicolor_layer() {
        let layers = build_theme_layers(&[], None);
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].theme, "hicolor");
        assert!(!layers[0].directories.is_empty());
    }
}
