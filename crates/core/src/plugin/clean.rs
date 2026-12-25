//! 导入命名清洗与重名追号。
//!
//! 规则：中文转不带声调的拼音、非法字符换连字符、连续连字符折叠、首尾去连字符、
//! 截断到 60 字符；清洗结果为空时兜底为 `plugin-<6位哈希>`；重名按 `-1`、`-2` 追号。
//! 清洗只发生在导入这条路，扫描已有目录时不合规的名字直接忽略。

use std::collections::BTreeSet;
use std::path::Path;

use cogx_fs as fs;
use pinyin::ToPinyin;

use crate::contract::PluginName;

/// 插件名最大长度（字符数），与契约一致。
pub const MAX_CLEAN_PLUGIN_NAME_LEN: usize = PluginName::MAX_LEN;

/// FNV-1a 64 位偏移基数。
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64 位质数。
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// 把原始目录名、包名、文件名或标题清洗成合规插件名。
///
/// 实现思路：逐字符切分——ASCII 字母数字转小写连续拼接，中文转不带声调拼音作为独立一段，
/// 其它字符当分隔符；各段用连字符拼接后折叠并去首尾，再按字符截断到 60；
/// 结果为空时用原始字节做 FNV-1a，取低 6 位十六进制生成 `plugin-xxxxxx`。
pub fn clean_plugin_name(raw: &str) -> String {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            current.push(ch.to_ascii_lowercase());
            continue;
        }
        let pinyin = ch.to_pinyin();
        if let Some(value) = pinyin {
            push_token(&mut tokens, &mut current);
            tokens.push(value.plain().to_string());
            continue;
        }
        push_token(&mut tokens, &mut current);
    }
    push_token(&mut tokens, &mut current);
    let joined = tokens.join("-");
    let trimmed = trim_hyphens(&joined);
    if trimmed.is_empty() {
        return fallback_plugin_name(raw);
    }
    truncate_plugin_name(&trimmed, MAX_CLEAN_PLUGIN_NAME_LEN)
}

// 把累计的 ASCII 段转入段列表并清空缓冲。
fn push_token(tokens: &mut Vec<String>, current: &mut String) {
    if !current.is_empty() {
        tokens.push(std::mem::take(current));
    }
}

// 折叠连续连字符并去掉首尾连字符；其余字符原样保留。
fn trim_hyphens(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut previous_hyphen = true;
    for ch in value.chars() {
        if ch == '-' {
            if previous_hyphen {
                continue;
            }
            output.push('-');
            previous_hyphen = true;
            continue;
        }
        output.push(ch);
        previous_hyphen = false;
    }
    while output.ends_with('-') {
        output.pop();
    }
    output
}

// 按字符数截断并去掉末尾残留连字符；调用方保证输入已非空且只含合法字符。
fn truncate_plugin_name(value: &str, max_chars: usize) -> String {
    let mut truncated = String::new();
    for ch in value.chars().take(max_chars) {
        truncated.push(ch);
    }
    while truncated.ends_with('-') {
        truncated.pop();
    }
    if truncated.is_empty() {
        return "plugin".to_string();
    }
    truncated
}

// 清洗结果为空时的兜底名字：`plugin-<6位 FNV-1a 哈希>`。
fn fallback_plugin_name(raw: &str) -> String {
    let hash = fnv1a_64(raw.as_bytes());
    let hex = format!("{hash:016x}");
    let start = hex.len().saturating_sub(6);
    format!("plugin-{}", &hex[start..])
}

// FNV-1a 64 位哈希：零依赖且跨版本稳定，保证兜底名字不随平台或库版本变化。
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// 在已占用名字集合里为原始名字清洗并追号：先试原名，重名则先截断原名再加 `-1`、`-2`…
///
/// 追号后长度始终不超过 60；截断时去掉末尾连字符，保证结果仍是合规插件名。
pub fn resolve_unique_plugin_name(raw: &str, taken: &BTreeSet<String>) -> String {
    let base = clean_plugin_name(raw);
    if !taken.contains(&base) {
        return base;
    }
    let mut index: u64 = 1;
    loop {
        let suffix = format!("-{index}");
        let max_base = MAX_CLEAN_PLUGIN_NAME_LEN.saturating_sub(suffix.len());
        let truncated = truncate_plugin_name(&base, max_base);
        let candidate = format!("{truncated}{suffix}");
        if !taken.contains(&candidate) {
            return candidate;
        }
        index += 1;
    }
}

/// 把目录下已有条目名加入占用集合；目录缺失或不可读时静默忽略。
///
/// `strip_source` 为 `Some` 时只收录带 `<source>.` 前缀的条目并去掉前缀，
/// 用于 `storage/<plugin_id>` 这类以插件标识命名的目录；读取失败条目直接跳过。
pub fn collect_occupied_names(
    directory: &Path,
    strip_source: Option<&str>,
    occupied: &mut BTreeSet<String>,
) {
    let entries = match fs::read_dir(directory) {
        Ok(value) => value,
        Err(_) => return,
    };
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let name = entry.file_name().to_string_lossy().to_string();
        match strip_source {
            Some(source) => {
                let prefix = format!("{source}.");
                if let Some(rest) = name.strip_prefix(&prefix)
                    && !rest.is_empty()
                {
                    occupied.insert(rest.to_string());
                }
            }
            None => {
                occupied.insert(name);
            }
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
