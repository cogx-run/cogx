//! 插件 `openUrl` 目标解析：只允许 http/https 外链。

use crate::error::CogxError;

/// 解析后的 openUrl 目标。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenUrlTarget {
    /// 交给系统浏览器打开的 http/https 地址。
    External(String),
}

/// 解析并校验目标地址；非 http/https 一律返回 INVALID_ARGUMENT。
pub fn parse_open_url_target(raw: &str) -> anyhow::Result<OpenUrlTarget> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CogxError::invalid_argument("open_url url must not be empty").into());
    }
    if trimmed
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(CogxError::invalid_argument(
            "open_url url must not contain whitespace or control characters",
        )
        .into());
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return Err(CogxError::invalid_argument("open_url url must include a scheme").into());
    };
    let scheme_lower = scheme.to_ascii_lowercase();
    if scheme_lower != "http" && scheme_lower != "https" {
        return Err(
            CogxError::invalid_argument("open_url only accepts http and https urls").into(),
        );
    }
    let host_part = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host_part.is_empty() {
        return Err(CogxError::invalid_argument("open_url url is missing a host").into());
    }
    Ok(OpenUrlTarget::External(trimmed.to_string()))
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
