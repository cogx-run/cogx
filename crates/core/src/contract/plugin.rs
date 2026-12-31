use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::identifiers::PluginId;
use super::identifiers::PluginMode;
use super::identifiers::PluginName;
use super::identifiers::SourceId;
use super::identifiers::WorkspaceId;

/// Solo 窗口首次启动的默认预设；之后由用户在控制中心调整。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SoloMeta {
    /// 默认窗口宽度（逻辑像素）。
    pub width: u32,
    /// 默认窗口高度（逻辑像素）。
    pub height: u32,
    /// 可缩放的最小宽度。
    pub min_width: u32,
    /// 可缩放的最小高度。
    pub min_height: u32,
    /// 是否显示系统原生标题栏与边框；默认显示。
    pub titlebar: bool,
    /// 是否允许缩放窗口；默认允许。
    pub resizable: bool,
    /// Webview 背景是否透明；默认不透明。
    pub transparent: bool,
}

impl Default for SoloMeta {
    fn default() -> Self {
        Self {
            width: 360,
            height: 480,
            min_width: 200,
            min_height: 200,
            titlebar: true,
            resizable: true,
            transparent: false,
        }
    }
}

/// Weblet 声明；存在合法 url 时进入网页小窗模式。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WebletMeta {
    /// 必填的远程页面地址，仅接受 http/https。
    pub url: String,
    #[serde(default)]
    /// 自定义 User-Agent，未声明时使用默认值。
    pub user_agent: Option<String>,
    #[serde(default)]
    /// 应用外跳转名单：命中时交给系统默认浏览器打开，其余 http/https 导航一律留在 Weblet 窗口内。
    pub open_external: Vec<String>,
}

/// 插件声明的网络访问权限项：允许访问的主机名与用途说明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NetworkPermission {
    /// 允许访问的主机名（小写）。
    pub host: String,
    /// 申请该权限的用途说明。
    #[serde(default)]
    pub reason: Option<String>,
}

/// 插件声明的工作区目录访问权限项：访问级别与用途说明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspacePermission {
    /// 访问级别：`read` 或 `write`。
    pub access: String,
    /// 申请该权限的用途说明。
    #[serde(default)]
    pub reason: Option<String>,
}

/// 单个 CSP 放宽项的用途说明。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CspPermission {
    /// 申请该放宽项的用途说明。
    #[serde(default)]
    pub reason: Option<String>,
}

/// 插件声明的 CSP 放宽项：目前只认 `static`（外部静态资源）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CspPermissions {
    /// 申请加载外部静态资源（样式、图片、媒体、字体）；仅声明，需用户授权。
    #[serde(default, rename = "static")]
    #[ts(rename = "static")]
    pub static_assets: Option<CspPermission>,
}

/// 插件声明的权限清单：网络主机白名单、工作区目录权限与 CSP 放宽项。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginPermissions {
    /// 网络主机白名单。
    #[serde(default)]
    pub network: Vec<NetworkPermission>,
    /// 工作区目录权限列表。
    #[serde(default)]
    pub workspace: Vec<WorkspacePermission>,
    /// CSP 放宽项申请。
    #[serde(default)]
    pub csp: CspPermissions,
}

/// 插件快捷键作用域：全局事件进入快捷键管理下拉框，局部事件只在插件页面聚焦时匹配。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PluginShortcutScope {
    /// 插件局部快捷键：注入脚本在插件页面内监听默认键并回调处理器。
    #[default]
    Plugin,
    /// 全局事件：由用户在控制中心绑定系统热键后经宿主分发。
    Global,
}

/// 插件在 `#cogx-meta` 的 `shortcuts` 中声明的一项快捷键事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginShortcutMeta {
    /// 插件内唯一的事件标识，小写字母、数字、连字符与下划线。
    pub id: String,
    /// 展示标题，缺省为 id。
    pub title: String,
    /// 作用域：`plugin`（默认）或 `global`。
    #[serde(default)]
    pub scope: PluginShortcutScope,
    /// 推荐快捷键，格式不合法的项不提供默认值。
    #[serde(default)]
    pub default: Option<String>,
}

/// `index.html` 合并降级后的只读元数据，扫描时生成并存入内存缓存。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginMeta {
    /// 展示名称，缺失时回退为插件目录名。
    pub title: String,
    /// 一句话简介。
    pub description: String,
    /// 语义化版本，缺失时为 `0.0.0`。
    pub version: String,
    /// 搜索与分类关键字。
    pub keywords: Vec<String>,
    /// 作者；缺省为空字符串。
    pub author: String,
    /// 插件目录内的相对图标路径，非法地址会被丢弃。
    pub icon: Option<String>,
    /// 默认打开形态。
    pub default_mode: PluginMode,
    /// 是否在导航栏展示。
    pub navbar: bool,
    /// Solo 窗口预设尺寸与外观。
    pub solo: SoloMeta,
    /// 网页小窗声明，合法 URL 才存在。
    pub weblet: Option<WebletMeta>,
    /// 插件声明的权限申请（网络出口与工作区目录）。
    pub permissions: PluginPermissions,
    /// 配置 schema（JSON Schema 子集），驱动控制中心生成配置表单。
    #[ts(type = "Record<string, unknown>")]
    pub config: Value,
    /// 快捷键声明：插件只声明事件与推荐键，用户绑定后由宿主分发。
    #[serde(default)]
    pub shortcuts: Vec<PluginShortcutMeta>,
}

impl PluginMeta {
    /// 计算导航栏有效开关：用户覆盖优先；否则 Weblet 默认开启，一般插件按 meta.navbar。
    pub fn resolve_navbar_enabled(&self, user_override: Option<bool>) -> bool {
        match user_override {
            Some(value) => value,
            None if self.weblet.is_some() => true,
            None => self.navbar,
        }
    }
}

/// 插件说明书内容：Markdown 或经过清理的 HTML。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "format", rename_all = "lowercase")]
#[ts(export)]
pub enum PluginReadme {
    /// Markdown 源文本，由控制中心渲染。
    Markdown { content: String },
    /// 原始 HTML，由控制中心用 sanitizer 清理后渲染。
    Html { content: String },
}

/// 插件故障类型，宿主据此提示用户，不自动关闭插件。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PluginFaultKind {
    PageStateTimeout,
    /// 插件页面整页加载失败（HTML 响应失败或页面加载超时）。
    PageLoadFailed,
}

/// 故障弹窗里的用户处理动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PluginFaultAction {
    /// 保留令牌重启插件。
    Restart,
    /// 终止插件实例运行。
    Terminate,
    /// 视为误报，保持插件运行。
    Dismiss,
}

/// 发给窗口层的插件故障通知。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginFault {
    /// 故障类型，决定弹窗文案与可选操作。
    pub kind: PluginFaultKind,
    /// 故障实例所属工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 故障实例的插件标识。
    pub plugin_id: PluginId,
    /// 出故障实例的插件域。
    pub domain: String,
    /// 面向用户的故障说明。
    pub message: String,
}

/// 工作区 `plugins.json` 里的插件登记项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginEntry {
    /// 插件来源标识。
    pub source: SourceId,
    /// 插件名（标识中点后的部分）。
    pub plugin_name: PluginName,
    /// 插件来自的源地址，用于换机恢复；本地、内置与挂载来源为空。
    #[serde(default)]
    pub source_url: Option<String>,
    /// 是否已添加到当前工作区；旧文件缺失该字段时按已添加处理，旧字段 `favorited` 读入时自动迁移。
    #[serde(default = "default_added", alias = "favorited")]
    pub added: bool,
    /// 是否在插件列表中启用。
    #[serde(default)]
    pub enabled: bool,
    /// 用户覆盖的默认模式；为空时使用元数据默认值。
    #[serde(default)]
    pub default_mode: Option<PluginMode>,
    /// 用户覆盖的导航栏显示开关。
    #[serde(default)]
    pub navbar: Option<bool>,
    /// 源码变化时是否自动重载。
    #[serde(default)]
    pub auto_reload: bool,
}

// 兼容旧插件清单：存在数组中的旧条目没有 added 字段，统一按已添加处理。
fn default_added() -> bool {
    true
}

impl PluginEntry {
    /// 磁盘上不重复存 plugin_id，加载时由 source 与 plugin_name 拼一次。
    pub fn plugin_id(&self) -> PluginId {
        PluginId::from_parts(&self.source, &self.plugin_name)
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::PluginEntry;
    use super::PluginMeta;
    use super::PluginPermissions;
    use super::SoloMeta;
    use super::WebletMeta;
    use crate::contract::identifiers::PluginId;
    use crate::contract::identifiers::PluginMode;
    use crate::contract::identifiers::PluginName;
    use crate::contract::identifiers::SourceId;

    // 构造测试元数据；weblet 为 true 时附带合法 Weblet 声明。
    fn sample_meta(navbar: bool, weblet: bool) -> PluginMeta {
        PluginMeta {
            title: "demo".to_string(),
            description: String::new(),
            version: "0.0.0".to_string(),
            keywords: Vec::new(),
            author: String::new(),
            icon: None,
            default_mode: PluginMode::Dock,
            navbar,
            solo: SoloMeta::default(),
            weblet: if weblet {
                Some(WebletMeta {
                    url: "https://example.com".to_string(),
                    user_agent: None,
                    open_external: Vec::new(),
                })
            } else {
                None
            },
            permissions: PluginPermissions::default(),
            config: serde_json::json!({}),
            shortcuts: Vec::new(),
        }
    }

    // 覆盖：导航栏有效开关的用户覆盖优先、Weblet 默认开启与一般插件按 meta.navbar。
    #[test]
    fn resolves_navbar_enabled_defaults_and_override() {
        let general_off = sample_meta(false, false);
        assert!(!general_off.resolve_navbar_enabled(None));
        assert!(general_off.resolve_navbar_enabled(Some(true)));
        assert!(!general_off.resolve_navbar_enabled(Some(false)));

        let general_on = sample_meta(true, false);
        assert!(general_on.resolve_navbar_enabled(None));
        assert!(!general_on.resolve_navbar_enabled(Some(false)));

        let weblet_off = sample_meta(false, true);
        assert!(weblet_off.resolve_navbar_enabled(None));
        assert!(!weblet_off.resolve_navbar_enabled(Some(false)));
        assert!(weblet_off.resolve_navbar_enabled(Some(true)));
    }

    // 覆盖：缺省开关字段落默认值，旧文件缺 added 按已添加处理，plugin_id 由来源与插件名拼出。
    #[test]
    fn plugin_entry_defaults_missing_optional_fields() -> anyhow::Result<()> {
        let entry: PluginEntry =
            serde_json::from_str("{\"source\":\"local\",\"plugin_name\":\"my-tool\"}")?;
        assert_eq!(entry.source, SourceId::local());
        assert_eq!(entry.plugin_name, PluginName::parse("my-tool")?);
        assert!(entry.added);
        assert!(!entry.enabled);
        assert_eq!(entry.default_mode, None);
        assert_eq!(entry.navbar, None);
        assert!(!entry.auto_reload);
        assert_eq!(entry.plugin_id(), PluginId::parse("local.my-tool")?);

        let value = serde_json::to_value(&entry)?;
        assert_eq!(
            value,
            serde_json::json!({
                "source": "local",
                "plugin_name": "my-tool",
                "source_url": null,
                "added": true,
                "enabled": false,
                "default_mode": null,
                "navbar": null,
                "auto_reload": false
            })
        );
        Ok(())
    }

    // 覆盖：内置来源的条目可被解析，旧字段 favorited=false 迁移为 added=false。
    #[test]
    fn plugin_entry_supports_built_in_disable_record() -> anyhow::Result<()> {
        let entry: PluginEntry = serde_json::from_str(
            "{\"source\":\"built-in\",\"plugin_name\":\"clock\",\"favorited\":false,\"enabled\":false}",
        )?;
        assert!(entry.source.is_built_in());
        assert!(!entry.added);
        assert!(!entry.enabled);
        assert_eq!(entry.plugin_id(), PluginId::parse("built-in.clock")?);
        Ok(())
    }

    // 覆盖：完整登记项 JSON 往返后一致。
    #[test]
    fn plugin_entry_round_trips() -> anyhow::Result<()> {
        let entry = PluginEntry {
            source: SourceId::local(),
            plugin_name: PluginName::parse("my-tool")?,
            source_url: None,
            added: true,
            enabled: true,
            default_mode: Some(PluginMode::Solo),
            navbar: Some(false),
            auto_reload: true,
        };
        let reparsed: PluginEntry = serde_json::from_str(&serde_json::to_string(&entry)?)?;
        assert_eq!(reparsed, entry);
        Ok(())
    }

    // 覆盖：缺失来源、非法来源与非法插件名在反序列化阶段被拒，保留来源可正常解析。
    #[test]
    fn plugin_entry_rejects_invalid_identity() {
        let missing_source = serde_json::from_str::<PluginEntry>("{\"plugin_name\":\"my-tool\"}");
        assert!(missing_source.is_err());
        let bad_source = serde_json::from_str::<PluginEntry>(
            "{\"source\":\"unknown\",\"plugin_name\":\"my-tool\"}",
        );
        assert!(bad_source.is_err());
        let reserved = serde_json::from_str::<PluginEntry>(
            "{\"source\":\"official\",\"plugin_name\":\"my-tool\"}",
        );
        assert!(reserved.is_ok());
        let bad_name =
            serde_json::from_str::<PluginEntry>("{\"source\":\"local\",\"plugin_name\":\"Bad\"}");
        assert!(bad_name.is_err());
    }

    // 覆盖：故障处理动作使用 snake_case 文本并准确往返。
    #[test]
    fn plugin_fault_action_uses_snake_case() -> anyhow::Result<()> {
        use super::PluginFaultAction;
        assert_eq!(
            serde_json::to_string(&PluginFaultAction::Restart)?,
            "\"restart\""
        );
        assert_eq!(
            serde_json::to_string(&PluginFaultAction::Terminate)?,
            "\"terminate\""
        );
        assert_eq!(
            serde_json::to_string(&PluginFaultAction::Dismiss)?,
            "\"dismiss\""
        );
        let parsed: PluginFaultAction = serde_json::from_str("\"dismiss\"")?;
        assert_eq!(parsed, PluginFaultAction::Dismiss);
        Ok(())
    }
}
