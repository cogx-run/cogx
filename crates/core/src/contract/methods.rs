//! 方法注册表：宿主 ui-api 与插件 API 的单一真相。
//!
//! 每个方法在这里声明一次名称、归属域、限流、二进制载荷、审计、权限与摘要；
//! 分发层、审计日志、方法清单导出与一致性测试都从这里读取，不再各自维护名单。

use crate::rate_limit::AUTH_REQUEST_LIMIT;
use crate::rate_limit::CONFIRM_LIMIT;
use crate::rate_limit::EMIT_LIMIT;
use crate::rate_limit::NOTIFY_LIMIT;
use crate::rate_limit::OPEN_URL_LIMIT;
use crate::rate_limit::PLUGIN_RUN_LIMIT;
use crate::rate_limit::RateLimitSpec;

/// 方法所需权限类别：用于审计授权标记与文档。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionKind {
    /// 免授权。
    None,
    /// 需要 workspace 授权（目录读写）。
    Workspace,
    /// 需要 network 授权（出网）。
    Fetch,
}

/// 单条方法声明。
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
    /// 构造宿主方法声明：全部宿主方法免授权、不限流、不收二进制载荷、不写插件审计。
    pub const fn host(name: &'static str, summary: &'static str) -> Self {
        Self {
            name,
            internal: false,
            audit: false,
            binary_payload: false,
            permission: PermissionKind::None,
            rate_limit: None,
            summary,
        }
    }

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

/// 宿主 ui-api 方法总表：全部宿主窗口共用，权限等效。
pub const HOST_METHODS: &[MethodSpec] = &[
    // workspace：工作区登记、详情、打开与外部目录
    MethodSpec::host("workspace.list", "列出全部已登记工作区"),
    MethodSpec::host("workspace.detail", "读取单个工作区"),
    MethodSpec::host("workspace.check_path", "检查目录是否可用于登记工作区"),
    MethodSpec::host("workspace.create", "登记或创建新工作区"),
    MethodSpec::host("workspace.update", "更新工作区名称与偏好"),
    MethodSpec::host("workspace.delete", "注销工作区登记并回收短 ID"),
    MethodSpec::host("workspace.open", "打开工作区运行时"),
    MethodSpec::host("workspace.close", "关闭工作区运行时"),
    MethodSpec::host("workspace.move", "移动工作区目录"),
    MethodSpec::host("workspace.relocate", "重新定位工作区目录"),
    MethodSpec::host("workspace.reorder", "调整工作区列表顺序"),
    MethodSpec::host("workspace.open_dir", "用已选程序打开工作区目录"),
    MethodSpec::host("workspace.files.list", "列出工作区目录内容（文件列表）"),
    MethodSpec::host("workspace.files.read", "读取工作区文件只读预览"),
    MethodSpec::host("workspace.files.search", "搜索工作区文件名与文本内容"),
    MethodSpec::host(
        "workspace.files.open",
        "由 Rust 解析文件处理器并打开文件标签页",
    ),
    MethodSpec::host(
        "workspace.files.open_with",
        "用指定启动器或系统默认程序打开工作区文件",
    ),
    MethodSpec::host(
        "workspace.files.open_window",
        "在独立预览窗口打开工作区文件",
    ),
    MethodSpec::host(
        "workspace.files.reveal",
        "在系统文件管理器中显示并选中工作区文件",
    ),
    MethodSpec::host("workspace.tabs.list", "读取工作区标签页列表与激活项"),
    MethodSpec::host("workspace.tabs.activate", "激活工作区指定标签页"),
    MethodSpec::host("workspace.tabs.close", "关闭工作区指定标签页"),
    MethodSpec::host("workspace.tabs.reorder", "调整工作区标签页顺序"),
    MethodSpec::host("workspace.tabs.close_all", "关闭工作区全部标签页"),
    // data：工作区数据管理
    MethodSpec::host("data.report", "统计工作区数据占用"),
    MethodSpec::host("data.residuals", "扫描残留数据与残留备份"),
    MethodSpec::host("data.cleanup", "清理插件配置、数据、授权或全部残留"),
    MethodSpec::host("data.clear_site_data", "清除 Weblet 站点数据"),
    // plugin：插件列表、详情、配置与源码操作
    MethodSpec::host("plugin.list", "列出工作区插件资源"),
    MethodSpec::host("plugin.detail", "读取插件资源与说明书"),
    MethodSpec::host("plugin.update", "合并更新插件登记项"),
    MethodSpec::host("plugin.config.get", "读取插件配置生效值与 schema"),
    MethodSpec::host("plugin.config.save", "保存插件配置"),
    MethodSpec::host("plugin.run", "按目标模式运行、聚焦或切换插件"),
    MethodSpec::host("plugin.close", "关闭插件实例"),
    MethodSpec::host("plugin.restart", "按当前或指定形态彻底重启插件实例"),
    MethodSpec::host("plugin.delete", "删除私有插件源码"),
    MethodSpec::host("plugin.clone", "克隆插件为新的私有插件"),
    MethodSpec::host(
        "plugin.open_source_dir",
        "在系统文件管理器中打开插件源码目录",
    ),
    // import：源码导入（插件与主题共用）
    MethodSpec::host("import.prepare", "展开暂存源码并扫描候选资源"),
    MethodSpec::host("import.commit", "把候选资源导入工作区"),
    MethodSpec::host("import.from_paths", "从本地路径创建导入暂存会话"),
    MethodSpec::host("import.clipboard", "读取系统剪贴板内容供源码导入"),
    // plugin 运行实例与 Solo 窗口控制
    MethodSpec::host("plugin.instances.list", "列出运行中插件实例快照"),
    MethodSpec::host("plugin.window.get", "读取插件 Solo 窗口外观设置"),
    MethodSpec::host("plugin.window.update", "更新插件 Solo 窗口外观设置"),
    MethodSpec::host("plugin.window.center", "把插件窗口居中"),
    MethodSpec::host("plugin.window.devtools", "开关插件窗口开发者工具"),
    // backup / preset / dock
    MethodSpec::host("backup.list", "列出插件或主题备份"),
    MethodSpec::host("backup.restore", "恢复指定备份快照"),
    MethodSpec::host("backup.delete", "删除单份源码备份快照"),
    MethodSpec::host("backup.cleanup", "按保留条数或天数清理备份"),
    MethodSpec::host("preset.list", "列出分屏预设"),
    MethodSpec::host("preset.detail", "读取单个分屏预设"),
    MethodSpec::host("preset.save", "保存分屏预设"),
    MethodSpec::host("preset.delete", "删除分屏预设"),
    MethodSpec::host("preset.run", "按目标模式运行分屏预设"),
    MethodSpec::host("preset.close", "关闭分屏预设"),
    MethodSpec::host("preset.reopen_slot", "重新打开分屏预设槽位中的插件"),
    MethodSpec::host("dock.get", "读取程序坞配置"),
    MethodSpec::host("dock.save", "保存程序坞配置"),
    // wallpaper：全局显示器壁纸槽位配置与启停
    MethodSpec::host("wallpaper.list", "列出全局显示器壁纸槽位"),
    MethodSpec::host("wallpaper.update", "保存显示器槽位选中的目标"),
    MethodSpec::host("wallpaper.start", "在指定显示器启动壁纸"),
    MethodSpec::host("wallpaper.stop", "停止指定显示器的壁纸"),
    // permission / trash
    MethodSpec::host("permission.list", "列出工作区全部授权记录"),
    MethodSpec::host("permission.detail", "读取单个插件授权记录"),
    MethodSpec::host("permission.list_entries", "列出授权文件树的目录与文件"),
    MethodSpec::host("permission.open_dialog", "打开独立授权弹窗"),
    MethodSpec::host("permission.save", "保存完整授权记录"),
    MethodSpec::host("trash.list", "列出回收站条目"),
    MethodSpec::host("trash.soft_delete", "把工作区文件移入回收站"),
    MethodSpec::host("trash.restore", "从回收站恢复条目"),
    MethodSpec::host("trash.purge", "彻底删除回收站条目"),
    MethodSpec::host("trash.empty", "清空回收站"),
    // log / cache / settings / system / source
    MethodSpec::host("log.list", "分页查询日志"),
    MethodSpec::host("log.filters", "读取日志筛选选项"),
    MethodSpec::host("log.export", "导出筛选后的日志"),
    MethodSpec::host("log.open_dir", "打开日志存储目录或导出目录"),
    MethodSpec::host("log.cleanup", "清理过期日志"),
    MethodSpec::host("cache.list", "扫描全局缓存"),
    MethodSpec::host("cache.clean", "清理指定缓存"),
    MethodSpec::host("settings.get", "读取全局设置"),
    MethodSpec::host("settings.update", "更新全局设置"),
    MethodSpec::host("system.autostart.get", "读取开机自启状态"),
    MethodSpec::host("system.autostart.set", "设置开机自启"),
    MethodSpec::host("system.system_proxy.get", "读取当前系统手动代理"),
    MethodSpec::host("detail.open", "打开插件详情、分屏预设编辑或说明书独立窗口"),
    MethodSpec::host("launcher.list", "列出内置、系统扫描与手动添加的启动器"),
    MethodSpec::host("launcher.scan", "重新扫描系统已安装应用"),
    MethodSpec::host("launcher.launch", "直接启动程序启动器"),
    MethodSpec::host("launcher.unhide", "取消隐藏程序启动器"),
    MethodSpec::host("launcher.add", "手动添加启动器"),
    MethodSpec::host("launcher.update", "更新启动器名称、图标、参数与能力"),
    MethodSpec::host("launcher.delete", "删除手动或扫描到的启动器"),
    MethodSpec::host("source.list", "列出挂载源"),
    MethodSpec::host("source.register", "登记本地挂载源"),
    MethodSpec::host("source.rescan", "重新扫描挂载源"),
    MethodSpec::host("source.rename", "重命名挂载源"),
    MethodSpec::host("source.open_dir", "在系统文件管理器中打开挂载源目录"),
    MethodSpec::host("source.remove", "移除挂载源"),
    // helper：AI 助手内置文档与提示词复制
    MethodSpec::host("helper.docs", "读取 AI 助手内置文档"),
    MethodSpec::host("helper.copy", "合并 AI 助手文档与工作区路径并复制到剪贴板"),
    // theme / ui：主题与 UI 管理
    MethodSpec::host("theme.list", "列出可用主题"),
    MethodSpec::host("theme.detail", "读取主题详情与说明书"),
    MethodSpec::host("theme.select", "切换全局或工作区主题"),
    MethodSpec::host("theme.schedule.save", "保存主题时间表"),
    MethodSpec::host("theme.clone", "克隆主题"),
    MethodSpec::host("theme.delete", "删除主题"),
    MethodSpec::host("theme.context.update", "上报控制中心当前域与工作区上下文"),
    MethodSpec::host("ui.list", "列出可用 UI"),
    MethodSpec::host("ui.detail", "读取 UI 详情"),
    MethodSpec::host("ui.select", "切换当前 UI 并重载窗口"),
    MethodSpec::host(
        "ui.open_control_settings",
        "打开控制中心并定位到工作区设置页面",
    ),
    MethodSpec::host("ui.open_workshop", "打开控制中心并定位到 CogX 工坊首页"),
    // window：宿主窗口控制与开发者工具
    MethodSpec::host("window.minimize", "最小化当前宿主窗口"),
    MethodSpec::host("window.toggle_maximize", "切换当前宿主窗口最大化状态"),
    MethodSpec::host("window.close", "关闭当前宿主窗口"),
    MethodSpec::host("window.start_dragging", "开始拖动当前宿主窗口"),
    MethodSpec::host("window.start_resize_dragging", "开始缩放当前宿主窗口"),
    MethodSpec::host("window.set_always_on_top", "设置当前宿主窗口置顶状态"),
    MethodSpec::host("window.get_state", "读取当前宿主窗口状态与平台"),
    MethodSpec::host("window.devtools.open", "打开指定或当前窗口的开发者工具"),
    // dialog：系统对话框与弹窗回执
    MethodSpec::host("dialog.pick_directory", "打开目录选择器"),
    MethodSpec::host("dialog.pick_files", "打开文件选择器"),
    MethodSpec::host("dialog.native_alert", "弹出系统原生提示"),
    MethodSpec::host("dialog.resolve", "统一处理各类弹窗回执"),
];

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
    MethodSpec::plugin("openUrl", "交给系统浏览器打开外部地址").rate_limit(&OPEN_URL_LIMIT),
    MethodSpec::plugin("requestAuth", "请求弹出授权提示窗").rate_limit(&AUTH_REQUEST_LIMIT),
    MethodSpec::plugin("plugin.run", "唤醒或启动指定插件").rate_limit(&PLUGIN_RUN_LIMIT),
    MethodSpec::plugin("plugin.exit", "结束自身实例"),
    // 出网
    MethodSpec::plugin("fetch", "经宿主代发 HTTP 请求，可带二进制载荷")
        .fetch_permission()
        .binary(),
];

/// 按名称查宿主方法声明。
pub fn host_method(name: &str) -> Option<&'static MethodSpec> {
    HOST_METHODS.iter().find(|item| item.name == name)
}

/// 按名称查插件方法声明。
pub fn plugin_method(name: &str) -> Option<&'static MethodSpec> {
    PLUGIN_METHODS.iter().find(|item| item.name == name)
}

/// 判断方法名是否属于宿主 ui-api。
pub fn is_host_method(name: &str) -> bool {
    host_method(name).is_some()
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::HOST_METHODS;
    use super::PLUGIN_METHODS;
    use super::host_method;
    use super::is_host_method;
    use super::plugin_method;

    // 覆盖：同一归属域内方法名唯一，宿主与插件同名靠归属域区分。
    #[test]
    fn method_names_are_unique_per_scope() {
        for table in [HOST_METHODS, PLUGIN_METHODS] {
            let mut names: Vec<&str> = table.iter().map(|item| item.name).collect();
            let total = names.len();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), total);
        }
        assert!(host_method("workspace.delete").is_some());
        assert!(plugin_method("workspace.delete").is_some());
    }

    // 覆盖：总表里的方法名都能被识别，未登记方法一律拒绝。
    #[test]
    fn known_methods_are_recognized() {
        assert!(is_host_method("dialog.resolve"));
        assert!(is_host_method("window.devtools.open"));
        assert!(is_host_method("workspace.list"));
        assert!(!is_host_method("not.exist"));
        assert!(plugin_method("storage.write").is_some());
        assert!(!plugin_method("not.exist").is_some());
    }

    // 覆盖：元数据标记与 API 约定一致：内部方法不审计、二进制方法白名单、授权与限流各归其位。
    #[test]
    fn method_metadata_matches_contract() -> anyhow::Result<()> {
        let internal = plugin_method("internal.ready")
            .ok_or_else(|| anyhow::anyhow!("internal.ready missing"))?;
        assert!(internal.internal);
        assert!(!internal.audit);
        for name in ["storage.write", "workspace.write", "fetch", "events.emit"] {
            let spec = plugin_method(name)
                .ok_or_else(|| anyhow::anyhow!("binary method missing: {name}"))?;
            assert!(spec.binary_payload, "{name} should accept binary payload");
        }
        let storage_read =
            plugin_method("storage.read").ok_or_else(|| anyhow::anyhow!("storage.read missing"))?;
        assert!(!storage_read.binary_payload);
        let workspace_read = plugin_method("workspace.read")
            .ok_or_else(|| anyhow::anyhow!("workspace.read missing"))?;
        assert_eq!(workspace_read.permission, super::PermissionKind::Workspace);
        let fetch = plugin_method("fetch").ok_or_else(|| anyhow::anyhow!("fetch missing"))?;
        assert_eq!(fetch.permission, super::PermissionKind::Fetch);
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
        for spec in HOST_METHODS.iter().chain(PLUGIN_METHODS.iter()) {
            assert!(!spec.summary.is_empty(), "{} missing summary", spec.name);
        }
        Ok(())
    }

    // 覆盖：导出前端方法清单到共享类型目录，供 ui-api 与 plugin-api 校验。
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
        output.push_str("export const HOST_METHODS = [\n");
        for spec in HOST_METHODS {
            output.push_str(&format!("  \"{}\",\n", spec.name));
        }
        output.push_str("] as const;\n\n");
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
        output.push_str("export type HostMethod = (typeof HOST_METHODS)[number];\n");
        output.push_str("export type PluginMethod = (typeof PLUGIN_METHODS)[number];\n");
        output
            .push_str("export type PluginPublicMethod = (typeof PLUGIN_PUBLIC_METHODS)[number];\n");
        std::fs::write(directory.join("methods.ts"), output)?;
        Ok(())
    }
}
