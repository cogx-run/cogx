//! 插件 `openUrl` 目标解析：只允许 http/https 外链与 `cogx://settings/open`。

use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use crate::error::CogxError;

/// 控制中心可定位的插件面板。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPanel {
    Permissions,
    Config,
}

/// 解析后的 openUrl 目标。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenUrlTarget {
    /// 交给系统浏览器打开的 http/https 地址。
    External(String),
    /// 定位控制中心工作区的插件面板。
    Settings {
        workspace_id: WorkspaceId,
        plugin_id: PluginId,
        panel: SettingsPanel,
    },
}

/// 解析并校验目标地址；非法地址返回 INVALID_ARGUMENT。
pub fn parse_open_url_target(raw: &str) -> anyhow::Result<OpenUrlTarget> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CogxError::invalid_argument("openUrl url must not be empty").into());
    }
    if trimmed
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(CogxError::invalid_argument(
            "openUrl url must not contain whitespace or control characters",
        )
        .into());
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return Err(CogxError::invalid_argument("openUrl url must include a scheme").into());
    };
    let scheme_lower = scheme.to_ascii_lowercase();
    if scheme_lower == "http" || scheme_lower == "https" {
        let host_part = rest.split(['/', '?', '#']).next().unwrap_or("");
        if host_part.is_empty() {
            return Err(CogxError::invalid_argument("openUrl url is missing a host").into());
        }
        return Ok(OpenUrlTarget::External(trimmed.to_string()));
    }
    if scheme_lower != "cogx" {
        return Err(CogxError::invalid_argument(
            "openUrl only accepts http, https or cogx://settings/open",
        )
        .into());
    }
    parse_settings_target(rest)
}

// 解析 `settings/open?workspace=&plugin=&panel=` 深链。
fn parse_settings_target(rest: &str) -> anyhow::Result<OpenUrlTarget> {
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    if path != "settings/open" {
        return Err(CogxError::invalid_argument("unsupported cogx openUrl target").into());
    }
    let mut workspace_text: Option<String> = None;
    let mut plugin_text: Option<String> = None;
    let mut panel_text: Option<String> = None;
    if let Some(query) = query {
        for pair in query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            match key {
                "workspace" => workspace_text = Some(value.to_string()),
                "plugin" => plugin_text = Some(value.to_string()),
                "panel" => panel_text = Some(value.to_string()),
                _ => {
                    return Err(
                        CogxError::invalid_argument("unsupported cogx settings parameter").into(),
                    );
                }
            }
        }
    }
    let workspace_text = workspace_text
        .ok_or_else(|| CogxError::invalid_argument("cogx settings url requires workspace"))?;
    let plugin_text = plugin_text
        .ok_or_else(|| CogxError::invalid_argument("cogx settings url requires plugin"))?;
    let panel_text = panel_text
        .ok_or_else(|| CogxError::invalid_argument("cogx settings url requires panel"))?;
    let workspace_id = WorkspaceId::parse(&workspace_text)?;
    let plugin_id = PluginId::parse(&plugin_text)?;
    let panel = match panel_text.as_str() {
        "permissions" => SettingsPanel::Permissions,
        "config" => SettingsPanel::Config,
        _ => {
            return Err(CogxError::invalid_argument(
                "cogx settings panel must be permissions or config",
            )
            .into());
        }
    };
    Ok(OpenUrlTarget::Settings {
        workspace_id,
        plugin_id,
        panel,
    })
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
