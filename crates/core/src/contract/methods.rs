//! 插件方法注册表：`window.cogx` 的方法、权限、限流、二进制载荷与摘要的唯一真相。
//!
//! 宿主 UI 与外部调用方的事件表在 `contract/host_api/events.rs`，两者不共用同一张表；
//! 分发层、审计日志、方法清单导出与一致性测试都从注册表读取，不再各自维护名单。

use crate::rate_limit::AUTH_REQUEST_LIMIT;
use crate::rate_limit::CONFIRM_LIMIT;
use crate::rate_limit::EMIT_LIMIT;
use crate::rate_limit::NOTIFY_LIMIT;
use crate::rate_limit::OPEN_URL_LIMIT;
use crate::rate_limit::PLUGIN_RUN_LIMIT;
use crate::rate_limit::RateLimitSpec;

/// 插件方法所需权限类别：用于审计授权标记与文档。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionKind {
    /// 免授权。
    None,
    /// 需要 workspace 授权（目录读写）。
    Workspace,
    /// 需要 network 授权（出网）。
    Fetch,
}

/// 单条插件方法声明。
#[derive(Debug, Clone, Copy)]
pub struct MethodSpec {
    /// 方法名（wire 名称）。
    pub name: &'static str,
    /// 是否为内部握手方法（不写审计日志）。
    pub internal: bool,
    /// 是否写 API 审计日志。
    pub audit: bool,
    /// 是否允许携带原始二进制载荷。
    pub binary_payload: bool,
    /// 权限类别。
    pub permission: PermissionKind,
    /// 限流规格；不限流为空。
    pub rate_limit: Option<&'static RateLimitSpec>,
    /// 一句话用途摘要。
    pub summary: &'static str,
}

impl MethodSpec {
    /// 构造公开插件方法声明：默认写审计、免授权、不限流、不收二进制载荷。
    pub const fn plugin(name: &'static str, summary: &'static str) -> Self {
        Self {
            name,
            internal: false,
            audit: true,
            binary_payload: false,
            permission: PermissionKind::None,
            rate_limit: None,
            summary,
        }
    }

    /// 标记为内部握手方法：不写审计日志。
    pub const fn internal(mut self) -> Self {
        self.internal = true;
        self.audit = false;
        self
    }

    /// 标记允许携带原始二进制载荷。
    pub const fn binary(mut self) -> Self {
        self.binary_payload = true;
        self
    }

    /// 标记需要 workspace 授权。
    pub const fn workspace_permission(mut self) -> Self {
        self.permission = PermissionKind::Workspace;
        self
    }

    /// 标记需要 network 授权。
    pub const fn fetch_permission(mut self) -> Self {
        self.permission = PermissionKind::Fetch;
        self
    }

    /// 绑定限流规格。
    pub const fn rate_limit(mut self, limit: &'static RateLimitSpec) -> Self {
        self.rate_limit = Some(limit);
        self
    }
}

/// 插件 API 方法总表：含 internal.* 握手方法；同一名称可与宿主方法重名，靠归属域区分。
pub const PLUGIN_METHODS: &[MethodSpec] = &[
    // 内部握手：不写审计日志
    MethodSpec::plugin("internal.ready", "页面就绪握手并下发状态同步间隔").internal(),
    MethodSpec::plugin("internal.page_ready", "上报资源加载与可绘制完成").internal(),
    MethodSpec::plugin("internal.page_state", "上报页面可见性状态").internal(),
    MethodSpec::plugin("internal.start_dragging", "请求宿主拖动当前窗口").internal(),
    MethodSpec::plugin("internal.open_devtools", "打开当前实例开发者工具").internal(),
    MethodSpec::plugin(
        "internal.open_plugin_settings",
        "打开控制中心并定位当前插件的设置面板",
    )
    .internal(),
    MethodSpec::plugin("internal.weblet_local_fetch", "Weblet 代读插件本地资源").internal(),
    // events
    MethodSpec::plugin("events.on", "订阅事件"),
    MethodSpec::plugin("events.off", "取消订阅事件"),
    MethodSpec::plugin("events.emit", "广播事件，可带二进制载荷")
        .binary()
        .rate_limit(&EMIT_LIMIT),
    // storage
    MethodSpec::plugin("storage.read", "读取插件数据文件"),
    MethodSpec::plugin("storage.write", "写入插件数据文件，可带二进制载荷").binary(),
    MethodSpec::plugin("storage.list", "列出插件数据目录"),
    MethodSpec::plugin("storage.delete", "删除插件数据文件"),
    MethodSpec::plugin("storage.usage", "查询插件数据用量"),
    // workspace
    MethodSpec::plugin("workspace.read", "读取工作区文件").workspace_permission(),
    MethodSpec::plugin("workspace.write", "写入工作区文件，可带二进制载荷")
        .workspace_permission()
        .binary(),
    MethodSpec::plugin("workspace.list", "列出工作区目录").workspace_permission(),
    MethodSpec::plugin("workspace.delete", "删除工作区文件").workspace_permission(),
    // timer
    MethodSpec::plugin("timer.every", "注册固定间隔定时器"),
    MethodSpec::plugin("timer.after", "注册延迟一次定时器"),
    MethodSpec::plugin("timer.at", "注册指定时刻定时器"),
    MethodSpec::plugin("timer.clear", "取消定时器"),
    // window：Solo 窗口控制
    MethodSpec::plugin("window.minimize", "最小化当前 Solo 窗口"),
    MethodSpec::plugin("window.toggle_maximize", "切换当前 Solo 窗口最大化状态"),
    MethodSpec::plugin("window.toggle_fullscreen", "切换当前 Solo 窗口全屏状态"),
    MethodSpec::plugin("window.close", "关闭当前 Solo 窗口"),
    MethodSpec::plugin("window.state", "读取当前 Solo 窗口状态"),
    // 通知、确认、外链、授权与实例控制
    MethodSpec::plugin("notify", "弹出宿主通知").rate_limit(&NOTIFY_LIMIT),
    MethodSpec::plugin("confirm", "弹出宿主确认窗").rate_limit(&CONFIRM_LIMIT),
    MethodSpec::plugin("open_url", "交给系统浏览器打开外部地址").rate_limit(&OPEN_URL_LIMIT),
    MethodSpec::plugin("request_auth", "请求弹出授权提示窗").rate_limit(&AUTH_REQUEST_LIMIT),
    MethodSpec::plugin("plugin.run", "唤醒或启动指定插件").rate_limit(&PLUGIN_RUN_LIMIT),
    MethodSpec::plugin("plugin.exit", "结束自身实例"),
    // 出网
    MethodSpec::plugin("fetch", "经宿主代发 HTTP 请求，可带二进制载荷")
        .fetch_permission()
        .binary(),
];

/// 按名称查插件方法声明。
pub fn plugin_method(name: &str) -> Option<&'static MethodSpec> {
    PLUGIN_METHODS.iter().find(|item| item.name == name)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::PLUGIN_METHODS;
    use super::plugin_method;

    // 覆盖：同一归属域内方法名唯一。
    #[test]
    fn method_names_are_unique() {
        let mut names: Vec<&str> = PLUGIN_METHODS.iter().map(|item| item.name).collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total);
    }

    // 覆盖：元数据标记与 API 约定一致：内部方法不审计、二进制方法白名单、授权与限流各归其位。
    #[test]
    fn method_metadata_matches_contract() {
        let internal = plugin_method("internal.ready");
        assert!(internal.map(|spec| spec.internal).unwrap_or(false));
        assert!(!internal.map(|spec| spec.audit).unwrap_or(true));
        for name in ["storage.write", "workspace.write", "fetch", "events.emit"] {
            let spec = plugin_method(name);
            assert!(
                spec.map(|item| item.binary_payload).unwrap_or(false),
                "{name} should accept binary payload"
            );
        }
        let storage_read = plugin_method("storage.read");
        assert!(!storage_read.map(|item| item.binary_payload).unwrap_or(true));
        let workspace_read = plugin_method("workspace.read");
        assert_eq!(
            workspace_read.map(|item| item.permission),
            Some(super::PermissionKind::Workspace)
        );
        let fetch = plugin_method("fetch");
        assert_eq!(
            fetch.map(|item| item.permission),
            Some(super::PermissionKind::Fetch)
        );
        assert!(
            plugin_method("notify")
                .and_then(|spec| spec.rate_limit)
                .is_some()
        );
        assert!(
            plugin_method("events.emit")
                .and_then(|spec| spec.rate_limit)
                .is_some()
        );
        assert!(
            plugin_method("storage.read")
                .and_then(|spec| spec.rate_limit)
                .is_none()
        );
        for spec in PLUGIN_METHODS {
            assert!(!spec.summary.is_empty(), "{} missing summary", spec.name);
        }
        assert!(!method_exists("not.exist"));
    }

    // 测试辅助：判断插件方法是否存在。
    fn method_exists(name: &str) -> bool {
        plugin_method(name).is_some()
    }

    // 覆盖：导出插件方法清单到共享类型目录，供 plugin-api 与文档校验。
    #[test]
    fn export_bindings_methods() -> anyhow::Result<()> {
        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("frontend")
            .join("shared")
            .join("types");
        std::fs::create_dir_all(&directory)?;
        let mut output = String::new();
        output.push_str("// 由 Rust 方法注册表自动生成，禁止手改。\n\n");
        output.push_str("export const PLUGIN_METHODS = [\n");
        for spec in PLUGIN_METHODS {
            output.push_str(&format!("  \"{}\",\n", spec.name));
        }
        output.push_str("] as const;\n\n");
        output.push_str("export const PLUGIN_PUBLIC_METHODS = [\n");
        for spec in PLUGIN_METHODS {
            if spec.internal {
                continue;
            }
            output.push_str(&format!("  \"{}\",\n", spec.name));
        }
        output.push_str("] as const;\n\n");
        output.push_str("export const PLUGIN_INTERNAL_METHODS = [\n");
        for spec in PLUGIN_METHODS {
            if !spec.internal {
                continue;
            }
            output.push_str(&format!("  \"{}\",\n", spec.name));
        }
        output.push_str("] as const;\n\n");
        for spec in PLUGIN_METHODS {
            if !spec.internal {
                continue;
            }
            let const_name = format!(
                "PLUGIN_METHOD_{}",
                spec.name.to_ascii_uppercase().replace('.', "_")
            );
            output.push_str(&format!("export const {const_name} = \"{}\";\n", spec.name));
        }
        output.push('\n');
        output.push_str("export type PluginMethod = (typeof PLUGIN_METHODS)[number];\n");
        output
            .push_str("export type PluginPublicMethod = (typeof PLUGIN_PUBLIC_METHODS)[number];\n");
        std::fs::write(directory.join("methods.ts"), output)?;
        Ok(())
    }
}
