use cogx_fs as fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use crate::error::CogxError;
use crate::plugin::RESERVED_API_SEGMENT;
use percent_encoding::percent_decode_str;

/// 文件 API 相对路径总长上限（按字符数计），避开 Windows 260 字符路径限制。
pub const MAX_RELATIVE_PATH_LEN: usize = 200;

/// Windows 保留设备名：全平台一律拒绝，避免同一插件在不同平台行为不同。
const WINDOWS_RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Windows 非法文件名字符集合（全平台统一拒绝）。
const ILLEGAL_PATH_CHARACTERS: [char; 8] = ['<', '>', ':', '"', '|', '?', '*', '\\'];

/// 路径比较/归一化键：去掉尾部斜杠，Windows 与 macOS 按大小写不敏感归一化。
///
/// 工作区登记表与挂载源哈希共用同一套规则，避免两处路径归一化漂移。
pub fn normalize_path_key(value: &str) -> String {
    let trimmed = value.trim_end_matches(['/', '\\']);
    let base = if trimmed.is_empty() { value } else { trimmed };
    if cfg!(any(target_os = "windows", target_os = "macos")) {
        return base.replace('\\', "/").to_lowercase();
    }
    base.to_string()
}

/// 把规范路径转成落盘字符串；Windows 盘符路径剥离 `\\?\` 扩展前缀便于展示与哈希。
pub fn path_to_text(path: &Path) -> anyhow::Result<String> {
    let text = match path.to_str() {
        Some(value) => value,
        None => {
            return Err(CogxError::invalid_argument("path must be valid UTF-8").into());
        }
    };
    #[cfg(windows)]
    {
        if let Some(stripped) = text.strip_prefix(r"\\?\")
            && stripped.as_bytes().get(1) == Some(&b':')
        {
            return Ok(stripped.to_string());
        }
    }
    Ok(text.to_string())
}

/// 点文件护盾判据：名称以 `.` 开头即隐藏，目录列表过滤与路径校验共用。
pub fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.')
}

/// 判断单个路径段是否是 Windows 保留设备名（大小写不敏感，带扩展名同样命中）。
pub fn is_reserved_windows_name(segment: &str) -> bool {
    let stem = match segment.split_once('.') {
        Some((before, _)) => before,
        None => segment,
    };
    let upper = stem.to_ascii_uppercase();
    WINDOWS_RESERVED_NAMES.contains(&upper.as_str())
}

/// 跨平台通用路径段校验：拒绝空段、`.`、`..`、控制字符与 Windows 非法字符。
fn validate_common_segment(segment: &str) -> anyhow::Result<()> {
    if segment.is_empty() || segment == "." || segment == ".." {
        return Err(CogxError::invalid_argument(format!(
            "relative path contains an invalid segment: {segment}"
        ))
        .into());
    }
    for character in segment.chars() {
        let code = character as u32;
        if code < 0x20 || code == 0x7f {
            return Err(CogxError::invalid_argument("path contains a control character").into());
        }
        if ILLEGAL_PATH_CHARACTERS.contains(&character) {
            return Err(CogxError::invalid_argument(format!(
                "path contains an illegal character: {character}"
            ))
            .into());
        }
    }
    Ok(())
}

/// 校验文件 API 相对路径：长度、相对路径、正斜杠、点文件护盾、非法字符与保留名。
///
/// 校验通过后原样返回；因为已经禁止 `.`、`..` 与空段，无需再做字符串折叠。
pub fn validate_relative_path(raw: &str) -> anyhow::Result<String> {
    if raw.is_empty() {
        return Err(CogxError::invalid_argument("path must not be empty").into());
    }
    let length = raw.chars().count();
    if length > MAX_RELATIVE_PATH_LEN {
        return Err(CogxError::invalid_argument(format!(
            "path exceeds {MAX_RELATIVE_PATH_LEN} characters: {length}"
        ))
        .into());
    }
    if raw.starts_with('/') {
        return Err(CogxError::invalid_argument("path must be relative").into());
    }
    for segment in raw.split('/') {
        validate_common_segment(segment)?;
        // 点文件护盾：任一段以点开头都拒绝，挡住 .git、.cogx 这类路径。
        if is_hidden_name(segment) {
            return Err(CogxError::invalid_argument(format!(
                "hidden path segment is not allowed: {segment}"
            ))
            .into());
        }
        // Windows 会静默去掉段尾空格与点，统一拒绝保证跨平台一致。
        if segment.ends_with(' ') || segment.ends_with('.') {
            return Err(CogxError::invalid_argument(format!(
                "path segment must not end with a space or dot: {segment}"
            ))
            .into());
        }
        if is_reserved_windows_name(segment) {
            return Err(CogxError::invalid_argument(format!(
                "path uses a reserved name: {segment}"
            ))
            .into());
        }
    }
    Ok(raw.to_string())
}

/// 校验资源管理器相对路径：允许 `.` 开头的真实名称，其余仍禁止空段、`.`、`..` 与非法字符。
pub fn validate_explorer_relative_path(raw: &str) -> anyhow::Result<String> {
    if raw.is_empty() {
        return Err(CogxError::invalid_argument("path must not be empty").into());
    }
    let length = raw.chars().count();
    if length > MAX_RELATIVE_PATH_LEN {
        return Err(CogxError::invalid_argument(format!(
            "path exceeds {MAX_RELATIVE_PATH_LEN} characters: {length}"
        ))
        .into());
    }
    if raw.starts_with('/') {
        return Err(CogxError::invalid_argument("path must be relative").into());
    }
    for segment in raw.split('/') {
        validate_common_segment(segment)?;
        if segment.ends_with(' ') || segment.ends_with('.') {
            return Err(CogxError::invalid_argument(format!(
                "path segment must not end with a space or dot: {segment}"
            ))
            .into());
        }
        if is_reserved_windows_name(segment) {
            return Err(CogxError::invalid_argument(format!(
                "path uses a reserved name: {segment}"
            ))
            .into());
        }
    }
    Ok(raw.to_string())
}

/// 基础相对路径安全检查，供静态资源等只关心逃逸的调用方复用（不含点文件护盾）。
fn ensure_safe_relative(raw: &str) -> anyhow::Result<()> {
    if raw.is_empty() {
        return Err(CogxError::invalid_argument("path must not be empty").into());
    }
    if raw.starts_with('/') {
        return Err(CogxError::invalid_argument("path must be relative").into());
    }
    for segment in raw.split('/') {
        validate_common_segment(segment)?;
    }
    Ok(())
}

/// 把相对路径解析到允许根内：逐段检查符号链接，真实路径越界一律拒绝。
///
/// 目标尚不存在时按字面返回根内路径，父目录不存在由调用方处理；
/// 损坏软链、循环软链、软链指向根外、父段不是目录都返回 `INVALID_ARGUMENT`。
pub fn resolve_within_root(root: &Path, relative: &str) -> anyhow::Result<PathBuf> {
    ensure_safe_relative(relative)?;
    let canonical_root = fs::canonicalize(root).map_err(|error| {
        CogxError::invalid_argument(format!(
            "failed to resolve allowed root {}: {error}",
            root.display()
        ))
    })?;
    let segments: Vec<&str> = relative.split('/').collect();
    let mut current = canonical_root.clone();
    for (index, segment) in segments.iter().enumerate() {
        let candidate = current.join(segment);
        let metadata = match fs::symlink_metadata(&candidate) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                // 这一段及其后续都不存在：剩余段已通过字符校验，直接按字面拼入。
                current = candidate;
                for rest in segments.iter().skip(index + 1) {
                    current.push(rest);
                }
                return Ok(current);
            }
            Err(error) => {
                return Err(CogxError::invalid_argument(format!(
                    "failed to inspect path segment {segment}: {error}"
                ))
                .into());
            }
        };
        if metadata.file_type().is_symlink() {
            let resolved = fs::canonicalize(&candidate).map_err(|error| {
                CogxError::invalid_argument(format!(
                    "failed to resolve symlink at {segment}: {error}"
                ))
            })?;
            if !resolved.starts_with(&canonical_root) {
                return Err(CogxError::invalid_argument(format!(
                    "path escapes the allowed root: {relative}"
                ))
                .into());
            }
            if index + 1 < segments.len() {
                let target_metadata = fs::metadata(&resolved).map_err(|error| {
                    CogxError::invalid_argument(format!(
                        "failed to inspect symlink target: {error}"
                    ))
                })?;
                if !target_metadata.is_dir() {
                    return Err(
                        CogxError::invalid_argument("path parent is not a directory").into(),
                    );
                }
            }
            current = resolved;
            continue;
        }
        if index + 1 < segments.len() && !metadata.is_dir() {
            return Err(CogxError::invalid_argument("path parent is not a directory").into());
        }
        current = candidate;
    }
    Ok(current)
}

/// 把已校验的 `/` 分隔相对路径逐段拼到根目录下。
///
/// 调用方必须保证 `relative` 已通过 `validate_relative_path` 或等价校验；
/// 使用逐段 push 而不是字符串拼接，避免 Windows 分隔符差异。
pub fn join_relative_path(root: &Path, relative: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    for segment in relative.split('/') {
        if segment.is_empty() {
            continue;
        }
        path.push(segment);
    }
    path
}

/// 解码并校验静态资源请求路径，返回资源根内的相对路径；不合法返回 None。
///
/// 规则：拒绝 `..`、`.`、任意以点开头的段、空段、反斜杠、NUL 与保留段 `__plugin_api`；
/// 根路径 `/` 映射到 `index.html`，目录路径（结尾 `/`）直接拒绝。
pub fn decode_static_path(raw_path: &str) -> Option<String> {
    if !raw_path.starts_with('/') {
        return None;
    }
    let decoded = match percent_decode_str(raw_path).decode_utf8() {
        Ok(value) => value,
        Err(_) => return None,
    };
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let trimmed = decoded.strip_prefix('/')?;
    if trimmed.is_empty() {
        return Some("index.html".to_string());
    }
    if trimmed.ends_with('/') {
        return None;
    }
    for segment in trimmed.split('/') {
        // 点文件护盾：`.`、`..` 与任意以点开头的段一律拒绝。
        if segment.is_empty() || segment.starts_with('.') {
            return None;
        }
        if segment == RESERVED_API_SEGMENT {
            return None;
        }
    }
    Some(trimmed.to_string())
}

/// 判断相对路径解析后是否是允许根内的普通文件；静态资源服务与文件读取共用。
pub fn is_file_within_root(root: &Path, relative: &str) -> bool {
    let resolved = match resolve_within_root(root, relative) {
        Ok(value) => value,
        Err(_) => return false,
    };
    match fs::metadata(&resolved) {
        Ok(metadata) => metadata.is_file(),
        Err(_) => false,
    }
}

/// 文件 API 组合入口：先按路径规则校验，再解析符号链接并确认仍在根内。
pub fn resolve_api_path(root: &Path, relative: &str) -> anyhow::Result<PathBuf> {
    let validated = validate_relative_path(relative)?;
    resolve_within_root(root, &validated)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
