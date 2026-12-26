//! 主题色阶预览：从主题 `common.css` 提取关键颜色变量，按文件指纹缓存后随主题列表返回。

use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use cogx_fs as fs;

use crate::contract::ThemePreviewView;
use crate::lock_recover;

use super::meta::ThemeMeta;

const MAX_CACHE_ENTRIES: usize = 512;

/// 主题预览色缓存：同一目录与文件指纹未变化时直接复用解析结果。
#[derive(Default)]
pub struct ThemePreviewCache {
    entries: std::sync::Mutex<HashMap<PathBuf, CachedPreview>>,
}

struct CachedPreview {
    fingerprint: String,
    preview: ThemePreviewView,
}

impl ThemePreviewCache {
    /// 取主题预览；按 common.css 列表的修改时间与大小判断缓存是否命中。
    pub fn preview_for_theme(&self, directory: &Path, meta: &ThemeMeta) -> ThemePreviewView {
        let fingerprint = theme_fingerprint(directory, meta);
        let key = directory.to_path_buf();
        self.cached(key, fingerprint, || read_theme_preview(directory, meta))
    }

    /// 取默认基调预览；读取 `assets/system/cogx-base.css` 并缓存。
    pub fn preview_for_base(&self, base_css: &Path) -> ThemePreviewView {
        let fingerprint = file_fingerprint(base_css);
        let key = base_css.to_path_buf();
        self.cached(key, fingerprint, || {
            let mut vars = HashMap::new();
            if let Ok(text) = fs::read_to_string(base_css) {
                collect_variables(&text, &mut vars);
            }
            build_preview(&vars)
        })
    }

    fn cached(
        &self,
        key: PathBuf,
        fingerprint: String,
        compute: impl FnOnce() -> ThemePreviewView,
    ) -> ThemePreviewView {
        {
            let guard = lock_recover(&self.entries);
            if let Some(entry) = guard.get(&key)
                && entry.fingerprint == fingerprint
            {
                return entry.preview.clone();
            }
        }
        let preview = compute();
        {
            let mut guard = lock_recover(&self.entries);
            if guard.len() >= MAX_CACHE_ENTRIES {
                guard.clear();
            }
            guard.insert(
                key,
                CachedPreview {
                    fingerprint,
                    preview: preview.clone(),
                },
            );
        }
        preview
    }
}

// 读取主题 `common.css` 并生成预览色阶；缺失字段回落到默认基调。
fn read_theme_preview(directory: &Path, meta: &ThemeMeta) -> ThemePreviewView {
    let mut vars = HashMap::new();
    for relative in &meta.style.common {
        let normalized = relative.strip_prefix("./").unwrap_or(relative);
        let path = directory.join(normalized);
        if let Ok(text) = fs::read_to_string(&path) {
            collect_variables(&text, &mut vars);
        }
    }
    build_preview(&vars)
}

/// 默认基调预览色阶，与 `assets/system/cogx-base.css` 的亮色默认值保持一致。
pub fn default_base_preview() -> ThemePreviewView {
    build_preview(&HashMap::new())
}

// 主题缓存指纹：由 common.css 相对路径与文件元信息拼成。
fn theme_fingerprint(directory: &Path, meta: &ThemeMeta) -> String {
    let mut parts: Vec<String> = Vec::new();
    for relative in &meta.style.common {
        let normalized = relative.strip_prefix("./").unwrap_or(relative);
        let path = directory.join(normalized);
        parts.push(format!("{relative}:{}", file_fingerprint(&path)));
    }
    parts.join("|")
}

// 单文件指纹：不存在返回 missing，存在则拼修改时间与长度。
fn file_fingerprint(path: &Path) -> String {
    let metadata = match fs::metadata(path) {
        Ok(value) => value,
        Err(_) => return "missing".to_string(),
    };
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{}:{}", modified, metadata.len())
}

// 从 CSS 文本提取 --name: value 变量；只做轻量扫描，不引入完整 CSS 解析器。
fn collect_variables(text: &str, vars: &mut HashMap<String, String>) {
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index + 2 < bytes.len() {
        if bytes[index] == b'-' && bytes[index + 1] == b'-' {
            let start = index;
            let mut cursor = index + 2;
            while cursor < bytes.len()
                && (bytes[cursor].is_ascii_alphanumeric()
                    || bytes[cursor] == b'-'
                    || bytes[cursor] == b'_')
            {
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b':' {
                let name = &text[start..cursor];
                let value_start = cursor + 1;
                let mut value_end = value_start;
                while value_end < bytes.len()
                    && bytes[value_end] != b';'
                    && bytes[value_end] != b'}'
                {
                    value_end += 1;
                }
                let value = text[value_start..value_end].trim();
                if !value.is_empty() {
                    vars.insert(name.to_string(), value.to_string());
                }
                index = value_end;
                continue;
            }
        }
        index += 1;
    }
}

// 按语义键组装预览色阶；变量解析失败时回落到默认基调。
fn build_preview(vars: &HashMap<String, String>) -> ThemePreviewView {
    let fallback = base_defaults();
    let pick = |name: &str| resolve_color(vars, name, &fallback);
    let mut chart: Vec<String> = Vec::new();
    for name in [
        "--chart-1",
        "--chart-2",
        "--chart-3",
        "--chart-4",
        "--chart-5",
    ] {
        chart.push(resolve_color(vars, name, &fallback));
    }
    ThemePreviewView {
        background: pick("--background"),
        foreground: pick("--foreground"),
        card: pick("--card"),
        primary: pick("--primary"),
        primary_foreground: pick("--primary-foreground"),
        secondary: pick("--secondary"),
        accent: pick("--accent"),
        muted: pick("--muted"),
        sidebar: pick("--sidebar"),
        border: pick("--border"),
        chart,
    }
}

// 默认基调色阶：与 cogx-base.css 保持一致，用于变量缺失时的兜底。
fn base_defaults() -> HashMap<String, String> {
    let entries = [
        ("--background", "#f9fafb"),
        ("--foreground", "#0f0f10"),
        ("--card", "#fdfdfe"),
        ("--primary", "#171b1f"),
        ("--primary-foreground", "#fafafa"),
        ("--secondary", "#eaebec"),
        ("--accent", "#e7e8e9"),
        ("--muted", "#eff0f1"),
        ("--sidebar", "#f5f6f7"),
        ("--border", "#dddedf"),
        ("--chart-1", "#83868a"),
        ("--chart-2", "#72757a"),
        ("--chart-3", "#5e6468"),
        ("--chart-4", "#515257"),
        ("--chart-5", "#3f4345"),
    ];
    let mut map = HashMap::new();
    for (name, value) in entries {
        map.insert(name.to_string(), value.to_string());
    }
    map
}

// 解析变量值并展开一层或多层 var(--x) 引用；失败时取兜底值。
fn resolve_color(
    vars: &HashMap<String, String>,
    name: &str,
    fallback: &HashMap<String, String>,
) -> String {
    let raw = match vars.get(name) {
        Some(value) => value.as_str(),
        None => return fallback.get(name).cloned().unwrap_or_default(),
    };
    let resolved = expand_vars(raw, vars);
    if resolved.is_empty() || resolved.contains("var(") {
        return fallback.get(name).cloned().unwrap_or_default();
    }
    resolved
}

// 最多展开四层 var(--x) 引用，避免循环引用卡死。
fn expand_vars(raw: &str, vars: &HashMap<String, String>) -> String {
    let mut value = raw.trim().to_string();
    for _ in 0..4 {
        let Some(start) = value.find("var(") else {
            break;
        };
        let rest = &value[start + 4..];
        let Some(end) = rest.find(')') else {
            break;
        };
        let name = rest[..end].split(',').next().unwrap_or("").trim();
        let Some(replacement) = vars.get(name) else {
            break;
        };
        let mut next = String::new();
        next.push_str(&value[..start]);
        next.push_str(replacement);
        next.push_str(&rest[end + 1..]);
        value = next;
    }
    value
}
