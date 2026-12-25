# ui-api.md

**受众**：CogX 宿主前端维护者，以及后续重写 UI 层的人。

**范围**：ui-api 的设计原则、传输约定、宿主 UI 权限、资源方法表、文件传输、推送事件与前端组合职责；方法契约以 `crates/core/src/contract/host_api/` 与 `src-tauri/src/host/` 为准，类型由 typegen 生成到 `frontend/shared/types`。

**目的**：把宿主前端与 Rust 的调用方式收口成一套管理后台风格资源接口。Rust 只做数据规范约束、持久化、服务端调度、通信、事件与重计算；列表筛选排序、状态合并、兼容判断、说明书清洗渲染等能由前端组合实现的事情全部放在前端。TS 客户端 `frontend/ui-api` 的唯一公共入口是 `@cogx/ui-api` 根路径，按资源组织为命名空间对象；TS 方法名完整沿用 wire 方法名（统一 snake_case，如 `api.plugin.runtime.window.set()` 对应 `plugin.runtime.window.set`），每个方法只接收一个对象参数（无参数则省略），字段与 Rust 生成的 `*Params` 完全同名，返回值与 Rust 响应对象完全一致且不再解包。整个前端只有两块接口：`plugin-api` 给插件开发者，`ui-api` 给 CogX 自己的 UI 层；UI 层不调用 `plugin-api`，插件也不能调用 `ui-api`。

## 设计原则

- **资源化命名**：集合用 `list`，单条完整信息用 `detail`，配置读取用 `get`，写入用 `set`，创建用 `create`，删除用 `delete`，其余业务操作保留明确动词。
- **列表不做视图拼装**：`list` 只返回资源本身，不夹带派生布尔值、聚合计数、标题列表或展示文案；列表筛选、排序与搜索全部由前端完成。
- **除日志外不分页**：所有 `list` 返回当前作用域的全部资源；只有日志由 Rust 做分页，因为日志读取与筛选成本高且不常驻内存。
- **重计算留在 Rust**：磁盘占用扫描、内存采样、日志读写、缓存会话扫描、导入解压、主题与 UI 扫描、运行实例快照、跨窗口主题清空与窗口重载由 Rust 执行；前端按需调用，不在页面里重复扫描。
- **前端组合优先**：插件有效开关、授权标记、工作区插件数量与标题、主题兼容性、内置与可删除判断、时间表编辑、说明书渲染与清洗、图标兜底色都由前端从原始资源组合。
- **写入仍由 Rust 校验**：所有 `set`、`create`、`delete` 与动作方法都在 Rust 侧做参数、权限、存在性与兼容性校验；前端组合出的结果不能绕过 Rust 约束。
- **响应直接给资源**：集合响应使用资源复数键（如 `{ workspaces }`），单条响应使用资源单数键（如 `{ workspace }`），动作响应使用 `{ ok: true }` 或最小结果字段；错误统一为 `{ code, message }`。
- **存储全部落盘**：宿主前端不使用 `localStorage`、`sessionStorage`、IndexedDB 或 Cookie 保存业务状态；需要持久化的设置、时间表与界面偏好统一写回 Rust 管理的文件。

## 入口与传输

- 宿主页面通过 `createHostClient()` 读取 `#cogx-bootstrap`、启动 WS 传输并返回 `HostClient`：`{ api, onOpen(handler), dispose() }`。`bootstrap` 与 `transport` 均不对外暴露；业务代码只调用 `client.api.<资源>.<方法>` 与 `client.onOpen`，不直接操作 `WebSocket` 或裸写 `invoke` / `listen`；`@cogx/ui-api/api/*`、`host*`、`transport` 等内部路径不对 UI 层开放。
- 宿主界面不再读取 WebView 的 `navigator.language`：控制中心与所有宿主窗口统一通过 `ui.language.get` 获取当前语言；启动时 Rust 已把默认设置写入 `settings.json`，`settings.get` 与 `ui.language.get` 返回的字段总是完整、具体，前端不再维护默认值副本。
- 所有 `api.*` 方法名、入参字段与返回值字段与 Rust `host_api` 契约一一对应且统一 snake_case：入参为单个对象（可选项可省略，显式 `null` 表示清空），返回值直接是本文列出的响应对象；前端按需组合原始资源，不做二次转换。
- 所有宿主窗口共用 WS 端点 `ws://cogx.localhost:<端口>/__plugin_api/ws`，只收发二进制帧：`[版本 u8][类型 u8][头长度 u32 大端][UTF-8 JSON 头][可选原始载荷]`；文本帧直接忽略并记警告。
- 请求头：`{ id, token, method, params }`。
- 响应头：`{ id, ok: true, result }` 或 `{ id, ok: false, error: { code, message } }`。
- 推送头：`{ event, sender, data, binary }`；宿主推送的 `sender` 固定为 `"CogX"`；`binary` 为 `true` 时 `data` 为 `null`，原始载荷在帧载荷区。
- 所有通信字段统一 snake_case；错误结构统一为 `{ code, message }`。
- 本地文件读取走插件域无状态 HTTP 静态资源服务，不走宿主 API；源码导入的文件字节走宿主域上传端点，见「文件传输」。
- 同一连接上的请求并发执行，慢调用不阻塞其它请求；写入同一文件的请求由文件层串行化。

## 宿主 UI 权限

宿主 UI 层全部属于宿主域：控制中心、工作区主窗、Dock、分屏预设窗与各类弹窗都使用同一套 `ui-api`，权限完全等效，可调用 `HOST_METHODS` 里的全部方法，不按窗口类型再做区分。

- 方法名总表 `HOST_METHODS` 是唯一清单；未登记方法返回 `NOT_SUPPORTED`，插件令牌调用宿主方法返回 `PERMISSION_DENIED`。
- `workspace_id` 等参数由方法自身校验工作区是否存在，不再按调用窗口限制可访问的工作区。
- 弹窗回调方法按传入编号处理通知、确认或故障；`dialog.permission_open_center` 与 `dialog.auth_dismiss` 仅在调用方是授权提示窗时关闭该提示窗。
- `ui.devtools.open` 的 `window_label` 必填且不能为空，可打开任意宿主窗口或插件窗口的开发工具。

## 资源与方法

TS 命名空间对象与 wire 方法一一对应，方法名不做驼峰改写：`api.workspace.list()` 对应 `workspace.list`，`api.workspace.open_dir({ workspace_id })` 对应 `workspace.open_dir`，`api.plugin.runtime.window.set()` 对应 `plugin.runtime.window.set`。每个方法的参数对象与 `crates/core/src/contract/host_api/params/` 里的 `*Params` 同源，返回值与 `host_api/results.rs` 或已有视图类型同源；typegen 会把两者一起导出到 `frontend/shared/types`。

### workspace

- `workspace.list` → `{ workspaces: WorkspaceView[] }`；返回全部已登记工作区。
- `workspace.detail({ workspace_id })` → `{ workspace: WorkspaceView }`
- `workspace.create({ path, name?, open_on_startup? })` → `{ workspace: WorkspaceView }`
- `workspace.set({ workspace_id, name?, open_on_startup?, clear_auth_on_update?, external_editor? })` → `{ workspace: WorkspaceView }`；至少传一个可选字段，否则 `INVALID_ARGUMENT`。
- `workspace.delete({ workspace_id })` → `{ ok: true }`；只注销登记并回收短 ID，磁盘文件保留。
- `workspace.open({ workspace_id })` → `{ workspace: WorkspaceView }`
- `workspace.close({ workspace_id })` → `{ workspace: WorkspaceView }`
- `workspace.move({ workspace_id, path })` → `{ workspace: WorkspaceView }`
- `workspace.relocate({ workspace_id, path })` → `{ workspace: WorkspaceView }`
- `workspace.reorder({ workspace_ids })` → `{ workspaces: WorkspaceView[] }`
- `workspace.open_dir({ workspace_id })` → `{ ok: true }`
- `workspace.open_editor({ workspace_id })` → `{ ok: true }`

`WorkspaceView` 只包含登记记录、运行时状态与工作区偏好，不再夹带插件数量、插件标题列表等派生展示字段：

- `workspace_id`、`name`、`path`、`last_opened_at`、`open_on_startup`。
- `open`：当前是否已在内存中打开。
- `missing`：磁盘目录当前是否不可用。
- `preferences`：`clear_auth_on_update`、`external_editor`、`theme`、`theme_schedule`。

### plugin

- `plugin.list({ workspace_id })` → `{ plugins: PluginView[] }`；合并已安装源码与 `plugins.json` 登记项，收藏条目按清单顺序在前，未收藏的已安装插件按名称在后。
- `plugin.detail({ workspace_id, plugin_id })` → `{ plugin: PluginView, readme: PluginReadme | null }`；读取完整元数据与说明书，说明书为原始 Markdown 或 HTML，由前端清洗渲染。
- `plugin.set({ workspace_id, plugin_id, favorited?, enabled?, auto_reload?, navbar?, open_with_workspace?, default_mode?, clear_default_mode? })` → `{ plugin: PluginView }`；未传任何字段时返回当前资源。
- `plugin.config.get({ workspace_id, plugin_id })` → `{ config: PluginConfig }`；配置 schema 从 `plugin.meta.config` 读取。
- `plugin.config.set({ workspace_id, plugin_id, config })` → `{ config: PluginConfig }`
- `plugin.open({ workspace_id, plugin_id })` → `{ ok: true }`
- `plugin.close({ workspace_id, plugin_id })` → `{ ok: true }`
- `plugin.delete({ workspace_id, plugin_id })` → `{ removed: boolean }`；只删私有插件源码，数据保留。
- `plugin.clone({ workspace_id, plugin_id, copy_data? })` → `{ plugin: PluginView }`
- `plugin.open_source_dir({ workspace_id, plugin_id })` → `{ ok: true }`

`PluginView` 只包含原始扫描结果与登记记录，不计算有效开关、授权标记、磁盘占用或运行状态：

- `plugin_id`、`source`、`plugin_name`。
- `installed`：本机是否存在可用源码目录；`false` 时 `meta` 为空，表示待安装插件。
- `domain`：插件域（不含端口），用于拼插件页面地址。
- `icon_path`：插件图标在插件域内的相对路径；无图标或校验失败为 `null`。前端按插件域与当前服务端口拼出图标地址，图标本身走静态资源线路加载。
- `meta`：`PluginMeta | null`，含标题、简介、版本、作者、关键字、默认形态、`weblet`、权限声明与配置 schema。
- `record`：`PluginEntry | null`，即 `plugins.json` 中的原始登记项，含收藏、启用、默认形态覆盖、导航栏覆盖、自动重载与随工作区启动。

#### plugin.runtime

- `plugin.runtime.list({ workspace_id })` → `{ instances: RunningPluginView[] }`；返回当前运行实例快照，包含形态、生命周期状态、启动时间、承载预设、Solo/Weblet 窗口状态、开发者工具开关与内存估算。
- 插件运行状态、授权标记与占用统计不在 `plugin.list` 里重复计算：前端并行调用 `plugin.runtime.list`、`permission.list` 与 `data.report` 后按 `plugin_id` 组合。
- `plugin.runtime.window.set({ workspace_id, plugin_id, always_on_top?, click_through?, frame?, opacity?, background_color? })` → `{ instance: RunningPluginView }`；`background_color` 传 `null` 清空。
- `plugin.runtime.window.switch_mode({ workspace_id, plugin_id, mode })` → `{ ok: true }`
- `plugin.runtime.window.center({ workspace_id, plugin_id })` → `{ instance: RunningPluginView }`
- `plugin.runtime.window.devtools({ workspace_id, plugin_id, open })` → `{ instance: RunningPluginView }`

#### plugin.import

- `plugin.import.prepare({ staging_id })` → `{ staging_id, source_name, candidates }`
- `plugin.import.from_paths({ paths })` → `{ outcomes: ImportPathOutcomeView[] }`；由 Rust 直接读取本地文件或目录创建就绪的暂存会话（点击选择文件/文件夹走原生选择器时使用），只接受绝对路径，逐项返回成功/失败结果；成功项的 `staging_id` 后续复用 `prepare` 与 `commit`
- `plugin.import.commit({ workspace_id, staging_ids })` → `{ outcomes: ImportOutcomeView[] }`
- `plugin.import.clipboard({ workspace_id, html, name? })` → `{ outcome: ImportOutcomeView }`

### permission

- `permission.list({ workspace_id })` → `{ records: PermissionRecordView[] }`；返回工作区全部已落盘授权记录，供前端与插件列表按 `plugin_id` 组合授权标记。
- `permission.detail({ workspace_id, plugin_id })` → `{ record: AuthRecord }`；缺失或损坏按未授权与默认配额处理。
- `permission.set({ workspace_id, plugin_id, network?, workspace?, csp?, quota_mb? })` → `{ record: AuthRecord }`；`network` 为 `{ host, allowed }`，`workspace` 为 `{ access, path, allowed }`，`csp` 为 `{ static? }`（布尔值表示是否放行外部静态资源），可一次更新多项；未传变更字段时返回当前记录。
- `permission.list_dirs({ workspace_id, path? })` → `{ dirs: string[] }`

`PermissionRecordView` 为 `{ plugin_id, record: AuthRecord }`；`AuthRecord` 的 `csp` 为 `{ static: boolean }`，默认 `false`。插件声明的权限申请来自 `plugin.meta.permissions`，不再在授权接口里重复返回。

### data

- `data.report({ workspace_id, record_usage? })` → `{ report: WorkspaceDataView }`；重计算接口，按需扫描各插件源码与数据占用、读取内存估算与启动阶段耗时；`record_usage` 默认 `false`，仅显式采样时写入 usage 快照日志，普通读取不落盘。
- `data.residuals({ workspace_id })` → `{ report: ResidualReportView }`；返回插件残留条目与已删除主题的残留备份列表 `theme_backups`。
- `data.cleanup({ workspace_id, plugin_id?, target })` → `{ freed_bytes, plugin_count, theme_backup_count }`；`target` 为 `config` / `storage` / `auth` / `all`。前三个必须带 `plugin_id`，`all` 忽略 `plugin_id` 并一并清理残留主题备份。
- `data.clear_site_data({ workspace_id, plugin_id })` → `{ cleared: boolean }`；非 Weblet 返回 `NOT_SUPPORTED`。

`WorkspaceDataView` 只保留 Rust 采集到的原始占用数据：`workspace_id`、`collected_at`、`cogx_memory_bytes`、`plugins: PluginUsageView[]`。`PluginUsageView` 为 `{ plugin_id, code_bytes, data_bytes, memory_bytes, last_write_at, startup_phases }`；插件名称、来源、配额与合计由前端从插件资源与授权记录组合。

### theme

- `theme.list({ workspace_id? })` → `{ themes: ThemeView[] }`；不带 `workspace_id` 为控制中心视角，只含内置与全局主题；带 `workspace_id` 时追加该工作区私有主题。
- `theme.detail({ workspace_id?, theme_id })` → `{ theme: ThemeView, readme: PluginReadme | null }`
- `theme.set({ workspace_id?, theme })` → `{ ok: true }`；空字符串表示清空主题；校验主题存在且与当前 UI 兼容。
- `theme.clone({ workspace_id, theme_id })` → `{ theme: ThemeView }`；克隆内置或全局主题为工作区私有主题，来源变为 `local`。
- `theme.delete({ workspace_id?, theme_id })` → `{ ok: true }`；删除前自动备份并清空引用它的主题选择与时间表规则；内置主题不可删除。
- `theme.schedule.get({ workspace_id? })` → `{ schedule: ThemeScheduleConfig }`；不带 `workspace_id` 读取控制中心时间表。
- `theme.schedule.set({ workspace_id?, schedule })` → `{ schedule: ThemeScheduleConfig }`；先校验时间格式与主题可用性再落盘，保存后立即按当前时间套用一次；定时执行由 Rust 统一调度，前端只负责编辑。

`ThemeView` 只包含主题元数据：`theme_id`、`source`、`title`、`version`、`author`、`description`、`keywords`、`ui`。主题名、是否内置、是否可删除、是否与当前 UI 兼容都由前端组合。

### ui

- `ui.list` → `{ uis: UiView[] }`
- `ui.detail({ ui_id })` → `{ ui: UiView, readme: PluginReadme | null }`
- `ui.set({ ui_id })` → `{ ok: true }`；切换 UI 由 Rust 校验页面入口、清空控制中心与全部工作区的主题选择及时间表并重载所有窗口；失败时弹系统提示、回写 `settings.json` 为内置默认 UI 并返回错误。
- `ui.language.get` → `{ language: UiLanguage }`；总是返回具体语言代码（`zh-cn` / `en`），启动时已按系统 locale 初始化并写入 `settings.json`。
- `ui.language.set({ language })` → `{ language: UiLanguage }`。
- `ui.devtools.open({ window_label })` → `{ ok: true }`；`window_label` 必填。

宿主托盘菜单、窗口标题与系统原生提示文案由 Rust 从 `@cogx/i18n` 共享字典读取，不再通过宿主 API 由前端推送。

`UiView` 只包含 UI 元数据：`ui_id`、`source`、`title`、`version`、`author`、`description`、`keywords`。当前启用项从 `settings.get` 的 `settings.ui` 读取，是否内置由来源前缀判断。

### preset / dock / backup

- `preset.list({ workspace_id })` → `{ presets: PresetView[] }`
- `preset.detail({ workspace_id, preset_id })` → `{ preset: PresetView }`
- `preset.set({ workspace_id, preset: PresetInput })` → `{ preset: PresetView }`；`preset_id` 为空表示新建。
- `preset.delete({ workspace_id, preset_id })` → `{ removed: boolean }`
- `preset.open({ workspace_id, preset_id })` → `{ preset: PresetView }`
- `preset.reopen_slot({ workspace_id, preset_id, plugin_id })` → `{ ok: true }`
- `dock.get({ workspace_id })` → `{ dock: DockConfig }`
- `dock.set({ workspace_id, dock: DockConfig })` → `{ dock: DockConfig }`
- `backup.list({ workspace_id?, kind?, target_id? })` → `{ backups: BackupView[] }`；备份由控制中心全局管理统一管理（与日志同级），插件与主题规则完全一致；`kind` 只区分目标类型，`target_id` 是插件标识或主题标识；不带 `workspace_id` 时同时返回全局主题备份。
- `backup.restore({ kind, workspace_id?, target_id, name })` → `{ restored: boolean }`；插件备份必带 `workspace_id`，主题备份不带 `workspace_id` 表示全局主题；回退前先为当前版本留一份快照，目标使用中（插件运行或主题当前选中）时拒绝。
- `backup.cleanup({ kind, workspace_id?, target_id, keep_count?, older_than_days? })` → `{ deleted_backups, freed_bytes }`；插件与主题使用同一套按保留条数/天数的清理规则。

### trash / log / cache / settings / system / source

- `trash.list({ workspace_id })` → `{ entries: TrashEntryView[], warn_bytes: number }`；`warn_bytes` 为宿主给出的提醒阈值常量，回收站总占用由前端按 `entries[].size_bytes` 累加后与它比较。
- `trash.soft_delete({ workspace_id, path })` → `{ entry: TrashEntryView }`
- `trash.restore({ workspace_id, trash_name })` → `{ entry: TrashEntryView }`
- `trash.purge({ workspace_id, trash_name })` → `{ removed: boolean }`
- `trash.empty({ workspace_id })` → `{ removed: number }`
- `log.list({ log_type?, levels?, workspace_id?, plugin_id?, page?, page_size? })` → `{ entries: LogEntryView[], page, page_size, total, has_more }`；日志由 Rust 筛选并分页，`page` 从 1 开始，默认 `page_size` 为 200，最大 1000。
- `log.export({ log_type?, levels?, workspace_id?, plugin_id? })` → `{ path, count, bytes }`
- `log.cleanup({ log_type?, before_date?, from_date?, to_date? })` → `{ deleted_files, freed_bytes }`
- `cache.list` → `{ cache_root, sessions: ImportSessionView[] }`；总占用由前端累加会话 `dir_bytes`。
- `cache.clean({ staging_ids?, clear_all? })` → `{ removed_sessions, freed_bytes }`；两者至少给一项。
- `settings.get` → `{ settings: GlobalSettings }`；启动时已把缺失字段用默认值补齐并写回 `settings.json`，返回结果总是完整字段（含具体 `language` 与默认 `ui`），前端默认值统一从这里读取。
- `settings.set({ startup_mode?, batch_startup_enabled?, exit_mode?, network_proxy? })` → `{ settings: GlobalSettings }`；字段缺省保持不变，`network_proxy` 传 `null` 清除代理。
- `system.autostart.get` → `{ enabled: boolean }`
- `system.autostart.set({ enabled })` → `{ enabled: boolean }`
- `source.mount.list` → `{ sources: MountSourceView[] }`
- `source.mount.register({ path })` → `{ source: MountSourceView }`
- `source.mount.rescan({ source_id })` → `{ source: MountSourceView }`
- `source.mount.remove({ source_id })` → `{ removed: boolean }`

### dialog

- `dialog.pick_directory({ title? })` → `{ path: string | null }`；取消返回 `null`。
- `dialog.pick_files({ title?, extensions? })` → `{ paths: string[] }`；打开系统原生文件选择器，`extensions` 为扩展名过滤列表，取消返回空数组。
- `dialog.native_alert({ title?, message, level? })` → `{ ok: true }`
- `dialog.notify_ack({ notification_id, action })` → `{ ok: true }`；`action` 为 `click` / `dismiss`。
- `dialog.confirm_respond({ request_id, confirmed })` → `{ resolved: boolean }`
- `dialog.fault_resolve({ fault_id, action })` → `{ resolved: boolean }`；`action` 为 `restart` / `terminate` / `dismiss`。
- `dialog.auth_dismiss` → `{ ok: true }`；仅授权提示窗自身调用时关闭当前提示窗。
- `dialog.permission_open_center({ workspace_id, plugin_id })` → `{ ok: true }`；定位控制中心对应插件授权面板，授权提示窗自身调用时同时关闭该提示窗。

## 文件传输

两条入口产出同一种暂存会话：

- 页面内拖入（HTML5 拖放）拿不到本地路径，文件字节不经过 WS 请求信封，统一走宿主域 HTTP 上传端点；请求头携带宿主窗口令牌 `Authorization: Bearer <token>`，请求体为原始字节，响应为 JSON。
- 点击选择文件或文件夹走系统原生选择器（`dialog.pick_files` / `dialog.pick_directory`），把路径交给 `plugin.import.from_paths`，由 Rust 直接读盘创建暂存会话（不做 HTTP 上传）。
- 两条入口都只写全局暂存目录，不直接改工作区；后续由 `plugin.import.prepare` 与 `plugin.import.commit` 完成导入。

- `POST /__plugin_api/import/upload?kind=<zip|html>&name=<文件名>` → `{ staging_id }`；上传单个 zip 或 HTML 文件。
- `POST /__plugin_api/import/begin?name=<目录名>` → `{ staging_id }`；建立一个目录导入会话。
- `PUT /__plugin_api/import/file?staging_id=<会话编号>&path=<相对路径>` → `{ ok: true }`；向目录会话写入单个文件。

TS 客户端统一封装为 `api.file.upload_single({ file, kind, options? })`、`api.file.begin_directory({ name, options? })` 与 `api.file.put_directory_file({ staging_id, path, file, options? })`，支持上传进度回调与中止信号；视图层不直接拼 HTTP 请求。

插件图标、插件说明书、主题说明书与 UI 说明书属于资源内容，分别从 `plugin.detail`、`theme.detail`、`ui.detail` 读取，不走文件传输接口。

## 推送事件

事件只携带最小变更标识，前端收到后重新拉取受影响资源；宿主不推送拼装好的视图快照。

- `language-changed`：界面语言变化，全部宿主窗口接收。
- `workspaces-changed`：工作区登记或打开状态变化，`data` 为 `{ workspace_id? }`；按 `workspace_id` 投递给控制中心与对应工作区窗口。
- `plugins-changed`：插件清单、偏好或运行状态变化，`data` 为 `{ workspace_id }`；按 `workspace_id` 投递给控制中心与对应工作区窗口。
- `permissions-changed`：插件授权变化，`data` 为 `{ workspace_id }`；按 `workspace_id` 投递。
- `presets-changed`：分屏预设变化，`data` 为 `{ workspace_id }`；按 `workspace_id` 投递。
- `dock-changed`：程序坞配置变化，`data` 为 `{ workspace_id }`；按 `workspace_id` 投递。
- `preset-focus`：聚焦某个预设视图，`data` 为 `{ workspace_id, preset_id }`；按 `workspace_id` 投递。
- `theme-changed`：主题选择变化，`data` 为 `{ workspace_id, theme }`；按 `workspace_id` 投递给控制中心与对应工作区窗口。
- `import-progress`：导入进度，`data` 为 `{ staging_id, phase, current, total }`；`phase` 取值 `copying`（目录复制，按文件数）、`extracting`（解压，按字节）、`importing`（导入，按插件数）；由控制中心页面监听处理。
- `settings-open`：控制中心插件面板定位请求，由控制中心页面监听处理。
- `plugin-rate-limit`：插件调用超限提示，由控制中心页面监听处理。
- 广播按 `data.workspace_id` 过滤：控制中心与弹窗接收全部事件，工作区类窗口只接收本工作区事件；弹窗只处理 `language-changed`，其余事件忽略。
- TS 侧统一用 `api.onPush(handler)` 注册推送处理器并返回取消订阅函数；同一客户端可注册多个处理器，事件名收窄为已知事件。运行期按 `HOST_PUSH_EVENTS` 白名单过滤未知事件；某个处理器抛错只记录日志，不影响同事件的其他处理器。
- TS 侧用 `client.onOpen(handler)` 订阅 WS 建立或重连成功事件，用于重新拉取资源；`client.dispose()` 停止重连并关闭连接。

## 前端组合职责

以下内容明确由前端根据原始资源计算，Rust 不再返回对应的派生字段：

- 插件有效状态：`favorited`、`enabled`（内置默认启用，普通插件需收藏且启用）、`auto_reload`、`navbar`（用户覆盖 > Weblet 默认开启 > `meta.navbar`）、`default_mode`（Weblet 固定 `solo`，其余按登记覆盖 > 元数据默认 > `dock`）。
- 插件派生展示：`configurable`（`meta.config` 非空）、`authorized_network` 与 `authorized_workspace`（由授权记录组合）、`running` / `running_mode` / `running_preset_id` / `state`（与运行实例列表按 `plugin_id` 关联）、代码与数据占用（从 `data.report` 关联）。
- 工作区派生展示：插件数量与插件标题列表（按需调用 `plugin.list` 后统计）、当前主题与主题时间表（读取 `workspace.preferences`）。
- 主题与 UI 派生展示：主题名、是否内置、是否可删除、当前启用 UI、主题与当前 UI 的兼容性（`ui` 含 `*` 或当前 UI 标识）、主题列表排序与筛选。
- 说明书展示：Markdown 渲染与 HTML 清洗统一在前端完成，Rust 只返回原始文本。
- 图标兜底：无图标时由前端按插件标识哈希生成兜底色与首字图标。
- 列表筛选、排序、搜索与分页展示：除 `log.list` 外均由前端在完整列表上完成。
- 时间表编辑：前端只编辑并提交 `ThemeScheduleConfig`，不启动本地计时器，不写本地存储。

## 契约类型

新契约在 `crates/core/src/contract/` 中定义并由 ts-rs 生成到 `frontend/shared/types`；Rust 字段与 TS 接口同名同义，不做二次转换。Host API 请求参数集中在 `crates/core/src/contract/host_api/params/`（workspace/data/plugin 在 `params.rs`，权限/备份/日志/缓存/设置/系统/源/回收站/预设/程序坞在 `params/resources.rs`，主题与 UI 在 `params/theme.rs`，对话框与弹窗回调在 `params/dialog.rs`）；响应契约集中在 `host_api/results.rs`，已有视图与结果类型直接复用。ui-api 不再手写 wire 响应形状，也没有参数转换层。

- 通用响应：`OkResult`、`RemovedResult`、`ResolvedResult`、`LanguageResult`、`SettingsResult`、`AutostartResult`、`CacheCleanResult`、`DataCleanupResult` 等。
- 资源响应：`WorkspaceListResult`、`WorkspaceResult`、`DataReportResult`、`DataResidualsResult`、`DataClearSiteDataResult`、`PluginListResult`、`PluginResult`、`PluginConfigResult`、`PluginImportPrepareResult`、`PluginImportCommitResult`、`PluginImportClipboardResult`、`PluginImportFromPathsResult`、`PluginRuntimeListResult`、`PluginRuntimeResult`、`BackupListResult`、`BackupRestoreResult`、`PresetListResult`、`PresetResult`、`DockResult`、`PermissionListResult`、`PermissionRecordResult`、`PermissionDirsResult`、`TrashEntryResult`、`TrashEmptyResult`、`MountSourceListResult`、`MountSourceResult`、`ThemeListResult`、`ThemeResult`、`ThemeScheduleResult`、`UiListResult`、`DialogPickDirectoryResult`、`DialogPickFilesResult`。
- 复用视图：`PluginDetailView`、`ThemeDetailView`、`UiDetailView`、`TrashListView`、`LogQueryResult`、`LogExportResult`、`LogCleanupResult`、`CacheListView`、`BackupCleanupResult`。

- 工作区：`WorkspaceView`（精简为登记记录、运行时状态与 `preferences`）、`WorkspacePreferences`、`WorkspaceCreateParams`、`WorkspaceUpdateParams`、`WorkspacePathParams`、`WorkspaceReorderParams`。
- 插件：`PluginView`、`PluginDetailView`、`PluginEntry`、`PluginMeta`、`PluginUpdateParams`、`PluginConfigSetParams`、`PluginCloneParams`、`PluginWindowUpdateParams`、`PluginRuntimeWindowModeParams`、`PluginRuntimeWindowDevtoolsParams`、`PluginImportPrepareParams`、`PluginImportCommitParams`、`PluginImportFromPathsParams`、`PluginImportClipboardParams`、`ImportPathOutcomeView`。
- 权限与数据：`PermissionRecordView`、`PermissionUpdateParams`、`PluginUsageView`、`WorkspaceDataView`、`ResidualReportView`。
- 外观：`ThemeView`、`ThemeDetailView`、`ThemeScheduleConfig`、`ThemeScheduleRule`、`ThemeSetParams`、`ThemeDetailParams`、`ThemeCloneParams`、`ThemeDeleteParams`、`ThemeScheduleGetParams`、`ThemeScheduleSetParams`、`UiView`、`UiDetailView`、`UiDetailParams`、`UiSetParams`、`UiLanguageSetParams`、`UiDevtoolsOpenParams`。
- 其他资源：`RunningPluginView`、`PresetView`、`PresetInput`、`PresetSetParams`、`PresetTargetParams`、`PresetSlotParams`、`DockConfig`、`DockSetParams`、`BackupView`、`BackupKind`、`BackupCleanupResult`、`ThemeBackupResidualView`、`TrashEntryView`、`TrashListView`、`LogEntryView`、`LogQueryResult`、`LogExportResult`、`LogCleanupResult`、`CacheListView`、`CacheCleanResult`、`GlobalSettings`、`SettingsSetParams`、`MountSourceView`、`ImportSessionView`、`ImportOutcomeView`、`UiLanguage`。

## 名词与概念

- **宿主域**：`cogx.localhost`，承载控制中心、工作区、Dock、预设与弹窗等宿主页面。
- **宿主 UI 权限**：宿主域内全部 UI 窗口共用同一套 `ui-api` 与同一份方法权限；插件令牌不能调用 `ui-api`，UI 层也不调用 `plugin-api`。
- **方法注册表**：`crates/core/src/contract/methods.rs` 的 `HOST_METHODS` 集中声明全部宿主方法及元数据，分发层据此校验；typegen 导出的 `frontend/shared/types/methods.ts` 约束 `ui-api` 的方法名参数，`ui-api` 内的方法覆盖测试校验每个 `HOST_METHODS` 都在 `api/*` 里有显式转发。
- **资源接口**：按资源组织的方法集合，统一使用 `list` / `detail` / `get` / `set` / `create` / `delete` 与明确动作动词，响应返回资源本体而非页面视图。
- **前端组合**：前端从多个原始资源接口拉取数据并在视图层合并派生状态，Rust 不计算展示字段。
- **重计算接口**：磁盘占用、内存采样、日志分页、缓存扫描等成本较高的读取接口，由 Rust 执行、前端按需调用。
- **文件传输**：宿主域 HTTP 上传端点，承载导入文件的原始字节，TS 客户端封装在 `api.file` 下。
- **工作区窗口**：`workspace.html`、`dock.html`、`presets.html` 的独立窗口令牌；权限与其它宿主窗口等效，仅按工作区归属过滤广播。
- **契约类型**：`contract/` 里带 `#[derive(TS)]` 的请求参数与资源结构，由 typegen 生成到 `frontend/shared/types`。
