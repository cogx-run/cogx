// 宿主页面类型与目标解析：页面白名单、查询参数推导与令牌身份匹配。

use cogx_core::contract::PresetId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::HostCapability;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;
use percent_encoding::percent_decode_str;

/// 宿主页面类型：全部 7 个入口都从同一个宿主域按路径提供。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HostPage {
    Control,
    Workspace,
    Dock,
    Presets,
    File,
    Detail,
    Dialog,
}

impl HostPage {
    /// 主题资源路由的作用域段。
    pub(crate) fn theme_scope(self) -> &'static str {
        match self {
            Self::Control => "theme-control",
            Self::Workspace => "theme-workspace",
            Self::Dock => "theme-dock",
            Self::Presets => "theme-presets",
            Self::File => "theme-file",
            Self::Detail => "theme-detail",
            Self::Dialog => "theme-dialog",
        }
    }

    /// 由主题资源路由的作用域段反查宿主页面类型。
    pub(crate) fn from_theme_scope(scope: &str) -> Option<Self> {
        [
            Self::Control,
            Self::Workspace,
            Self::Dock,
            Self::Presets,
            Self::File,
            Self::Detail,
            Self::Dialog,
        ]
        .into_iter()
        .find(|page| page.theme_scope() == scope)
    }
}

/// 把宿主窗口类型映射到页面类型；插件承载窗口没有独立页面作用域。
pub(crate) fn host_page_of(kind: WindowKind) -> Option<HostPage> {
    match kind {
        WindowKind::Control => Some(HostPage::Control),
        WindowKind::Workspace => Some(HostPage::Workspace),
        WindowKind::Dock => Some(HostPage::Dock),
        WindowKind::Presets => Some(HostPage::Presets),
        WindowKind::FilePreview => Some(HostPage::File),
        WindowKind::Detail => Some(HostPage::Detail),
        WindowKind::DialogNotify
        | WindowKind::DialogConfirm
        | WindowKind::DialogFault
        | WindowKind::DialogAuth => Some(HostPage::Dialog),
        WindowKind::Solo | WindowKind::DockPlugin | WindowKind::Wallpaper => None,
    }
}

/// 解析后的宿主页面目标：令牌标签与工作区/预设定位参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HostPageTarget {
    pub(super) page: HostPage,
    pub(super) window_label: String,
    pub(super) workspace_id: Option<WorkspaceId>,
    pub(super) preset_id: Option<PresetId>,
}

// 宿主域 HTML 白名单：7 个页面入口，其余非 HTML 资源共用；旧子域与未知页面一律 404。
pub(super) fn host_page_allowed(relative: &str) -> bool {
    if !relative.to_ascii_lowercase().ends_with(".html") {
        return true;
    }
    matches!(
        host_page_from_path(relative),
        Some(
            HostPage::Control
                | HostPage::Workspace
                | HostPage::Dock
                | HostPage::Presets
                | HostPage::File
                | HostPage::Detail
                | HostPage::Dialog
        )
    )
}

/// 按路径识别 7 个宿主页面入口。
pub(super) fn host_page_from_path(relative: &str) -> Option<HostPage> {
    match relative {
        "index.html" => Some(HostPage::Control),
        "workspace.html" => Some(HostPage::Workspace),
        "dock.html" => Some(HostPage::Dock),
        "presets.html" => Some(HostPage::Presets),
        "file.html" => Some(HostPage::File),
        "detail.html" => Some(HostPage::Detail),
        "dialog.html" => Some(HostPage::Dialog),
        _ => None,
    }
}

// 解析宿主页面目标：控制中心固定窗口标签；工作区/程序坞/预设由查询参数推导；dialog 必须显式携带。
pub(super) fn resolve_host_page_target(
    relative: &str,
    query: Option<&str>,
) -> Option<HostPageTarget> {
    let page = host_page_from_path(relative)?;
    match page {
        HostPage::Control => Some(HostPageTarget {
            page,
            window_label: "control".to_string(),
            workspace_id: None,
            preset_id: None,
        }),
        HostPage::Workspace => {
            let workspace_text = query_param(query, "workspace")?;
            let workspace_id = WorkspaceId::parse(&workspace_text).ok()?;
            let window_label = cogx_core::address::workspace_label(&workspace_id);
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: Some(workspace_id),
                preset_id: None,
            })
        }
        HostPage::Dock => {
            let workspace_text = query_param(query, "workspace")?;
            let workspace_id = WorkspaceId::parse(&workspace_text).ok()?;
            let window_label = cogx_core::address::dock_window_label(&workspace_id);
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: Some(workspace_id),
                preset_id: None,
            })
        }
        HostPage::Presets => {
            let workspace_text = query_param(query, "workspace")?;
            let preset_text = query_param(query, "preset")?;
            let workspace_id = WorkspaceId::parse(&workspace_text).ok()?;
            let preset_id = PresetId::parse(&preset_text).ok()?;
            let window_label = query_param(query, "window_label")
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| {
                    cogx_core::address::preset_window_label(&workspace_id, &preset_id)
                });
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: Some(workspace_id),
                preset_id: Some(preset_id),
            })
        }
        HostPage::File => {
            let workspace_text = query_param(query, "workspace")?;
            let workspace_id = WorkspaceId::parse(&workspace_text).ok()?;
            let window_label =
                query_param(query, "window_label").filter(|value| !value.is_empty())?;
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: Some(workspace_id),
                preset_id: None,
            })
        }
        HostPage::Detail => {
            let workspace_text = query_param(query, "workspace")?;
            let workspace_id = WorkspaceId::parse(&workspace_text).ok()?;
            let window_label =
                query_param(query, "window_label").filter(|value| !value.is_empty())?;
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: Some(workspace_id),
                preset_id: None,
            })
        }
        HostPage::Dialog => {
            let window_label =
                query_param(query, "window_label").filter(|value| !value.is_empty())?;
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: None,
                preset_id: None,
            })
        }
    }
}

// 校验窗口令牌身份与宿主页面归属：页面类型、工作区、预设与标签必须匹配。
pub(super) fn host_window_matches_page(target: &HostPageTarget, identity: &TokenIdentity) -> bool {
    match target.page {
        HostPage::Control => identity.window_kind() == WindowKind::Control,
        HostPage::Workspace => {
            identity.window_kind() == WindowKind::Workspace
                && identity.workspace_id() == target.workspace_id.as_ref()
        }
        HostPage::Dock => {
            identity.window_kind() == WindowKind::Dock
                && identity.workspace_id() == target.workspace_id.as_ref()
                && identity.capability() == Some(&HostCapability::Dock)
        }
        HostPage::Presets => {
            identity.window_kind() == WindowKind::Presets
                && identity.workspace_id() == target.workspace_id.as_ref()
                && match target.preset_id.clone() {
                    Some(preset_id) => {
                        identity.capability() == Some(&HostCapability::Preset(preset_id))
                    }
                    None => false,
                }
        }
        HostPage::File => {
            identity.window_kind() == WindowKind::FilePreview
                && identity.workspace_id() == target.workspace_id.as_ref()
                && identity.window_label() == Some(target.window_label.as_str())
        }
        HostPage::Detail => {
            identity.window_kind() == WindowKind::Detail
                && identity.workspace_id() == target.workspace_id.as_ref()
                && identity.window_label() == Some(target.window_label.as_str())
        }
        HostPage::Dialog => {
            matches!(
                identity.window_kind(),
                WindowKind::DialogNotify
                    | WindowKind::DialogConfirm
                    | WindowKind::DialogFault
                    | WindowKind::DialogAuth
            ) && identity.window_label() == Some(target.window_label.as_str())
        }
    }
}

// 从查询串读取指定参数并做 URL 百分号解码；不存在或解码失败返回 None。
pub(super) fn query_param(query: Option<&str>, wanted: &str) -> Option<String> {
    let query = query?;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_key, raw_value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        let key = match percent_decode_str(raw_key).decode_utf8() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if key != wanted {
            continue;
        }
        let value = match percent_decode_str(raw_value).decode_utf8() {
            Ok(value) => value,
            Err(_) => return None,
        };
        return Some(value.into_owned());
    }
    None
}
