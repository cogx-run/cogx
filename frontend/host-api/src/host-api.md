# host-api.md

**受众**：CogX 宿主前端维护者。

**范围**：host-api（独立项目，位于 `frontend/host-api`，导入路径 `@host-api`）客户端装配、WS 二进制帧信封、宿主方法表、窗口作用域、推送事件与上传端点。

**目的**：统一宿主前端与 Rust 的调用方式；新增或修改方法时，同步更新本文档、`host-types.ts` 与 `host.ts`。宿主全部 5 个前端页面的能力入口都是 host-api。

## 入口与传输

- 宿主页面通过 `createHostClient()` 读取页面注入的 `#cogx-bootstrap`，得到 `bootstrap`（含 `token`、`ws_url` 与 `language`：Rust 存储的当前界面语言，尚未设置时为 `null`）、`transport`、`api`；业务代码只调用 `client.api.*`，不直接操作 `WebSocket` 或裸写 `invoke` / `listen`。
- 语言约定：只支持具体语言代码 `zh-cn` / `en`，不保存 `system`。`navigator.language` 兜底与 `language.set` 只在控制中心窗口执行（控制中心启动时 `language.get` 为空则用 `navigator.language` 归一化后写入）；其他宿主窗口只读取引导语言并通过 `language-changed` 推送跟随，同时调用 `ui.set_labels` 下发托盘与窗口标题文案。
- 前端字典位于 `frontend/views/src/i18n/locales/{zh-cn,en}.json`：控制中心经 `vue-i18n` 消费，原生 TS 窗口与工具经 `@src/i18n` 的 `t()` 读取同一份字典；错误码翻译器由视图层通过 `setHostErrorTranslator` 注入，`@host-api/error.ts` 本身不依赖视图/i18n，未知 `code` 回退后端 `message`。
- `host-types.ts` 只声明 `HostApi` 方法表、参数与 wire 结果形状；`host.ts` 只负责参数整形与结果解包。
- 所有宿主窗口共用 WS 端点 `ws://cogx.localhost:<端口>/__cogxapi/ws`，只收发二进制帧：`[版本 u8][类型 u8][头长度 u32 大端][UTF-8 JSON 头][可选原始载荷]`。文本帧直接忽略并记警告。
- 请求头：`{ id, token, method, params }`。
- 响应头：`{ id, ok: true, result }` 或 `{ id, ok: false, error: { code, message } }`。
- 推送头：`{ event, sender, data, binary }`；宿主推送的 `sender` 固定为 `"CogX"`；`binary` 为 `true` 时 `data` 为 `null`，原始载荷在帧载荷区。
- 所有通信字段统一 snake_case；宿主与插件错误结构统一为 `{ code, message }`，不再携带 `actionUrl` / `action_url`。
- 本地文件读取走插件域无状态 HTTP 静态资源服务，不走宿主 API。

## 窗口作用域

- 控制中心令牌：可调用全部宿主方法（含 `settings.*`、`language.set`），接收全部推送。
- 工作区窗口令牌（`workspace.html`、`dock.html` 与 `presets.html` 的独立窗口能力令牌）：只允许本工作区的 `workspace.list/open/data_report/residual_list/reset_config/delete_storage/clear_auth/residual_cleanup_all`、运行时 `plugin.list/set_favorite/set_enabled/set_auto_reload/set_navbar/open/close/clone/running_list/set_window_appearance/switch_mode/center_window/set_window_devtools/prepare_staging/import_staging/import_clipboard`、`backup.list/restore/cleanup`、`preset.*`、`dock.*`、`permission.*`、`trash.*`、`dialog.pick_directory`、`dialog.native_alert`、`language.get`、`ui.set_labels`、`internal.open_devtools`；只接收本工作区事件（含 `presets-changed`、`dock-changed`、`preset-focus`）与 `import-progress`、`language-changed`。
- 通知/确认浮窗令牌：只能调用自身的 `notify.click` / `notify.dismiss` 或 `confirm.respond`，以及 `language.get`、`ui.set_labels`、`dialog.native_alert`；接收 `language-changed`。
- 故障弹窗令牌：只能调用自身的 `fault.resolve`（`restart` / `terminate` / `dismiss`）、`language.get`、`ui.set_labels`、`dialog.native_alert` 与 `internal.open_devtools`；接收 `language-changed`。
- 授权提示窗令牌：只能调用 `permission.open_center({ workspace_id, plugin_id })`（目标必须与自身绑定工作区/插件一致）、`auth.dismiss`、`language.get`、`ui.set_labels`、`dialog.native_alert` 与 `internal.open_devtools`；接收 `language-changed`。
- 所有宿主页面统一使用宿主域 `cogx.localhost`（同名不同路径的 5 个 HTML 入口），按窗口令牌作用域隔离；`language.set` 仅控制中心令牌可调用，其他窗口令牌一律 `PERMISSION_DENIED`。

## 方法与返回

- `workspace.list` → `{ workspaces }`；`WorkspaceView` 含登记字段、`open`，以及派生字段 `theme_color`（按短 ID 哈希映射固定色板，不落盘）、`missing`（磁盘路径失效）、`plugin_count`、`plugin_titles`（已识别插件展示名列表）、`clear_auth_on_update` 与 `external_editor`（`vscode` / `cursor`，来自 `workspace.json` 偏好）
- `workspace.register({ path, name?, open_on_startup? })` → `{ workspace }`
- `workspace.open({ workspace_id })` / `workspace.close({ workspace_id })` / `workspace.set_open_on_startup({ workspace_id, open_on_startup })` → `{ workspace }`
- `workspace.rename({ workspace_id, name })` → `{ workspace }`；名称非空且唯一
- `workspace.unregister({ workspace_id })` → `{ workspace }`；移除索引并回收短 ID，磁盘文件保留，同时清理该工作区插件站点数据 profile（工作区未打开时临时扫描已安装与已收藏插件）
- `workspace.move({ workspace_id, path })` → `{ workspace }`；移动目录并更新索引，保留短 ID 与站点数据（目标已存在且为目录时搬入其下）
- `workspace.relocate({ workspace_id, path })` → `{ workspace }`；为失效工作区重新定位目录
- `workspace.reorder({ workspace_ids })` → `{ workspaces }`；数组顺序即启动顺序，第一项为默认工作区
- `workspace.open_dir({ workspace_id })` → `{ ok }`；在系统文件管理器中打开工作区目录
- `workspace.update_preferences({ workspace_id, clear_auth_on_update?, external_editor? })` → `{ workspace }`；写回 `workspace.json` 的工作区级偏好
- `workspace.open_editor({ workspace_id })` → `{ ok }`；按工作区选择的 `external_editor` 启动 `code` 或 `cursor` 打开工作区目录
- `system.proxy_get` → `{ proxy }`；返回当前网络代理地址或 `null`
- `system.proxy_set({ proxy })` → `{ proxy }`；`proxy` 为 `http` / `https` / `socks5` / `socks5h` 地址，传 `null` 清除；保存后所有 `cogx.fetch` 出网代发走该代理
- `system.autostart_get` → `{ enabled }`；读取开机自启开关状态
- `system.autostart_set({ enabled })` → `{ enabled }`；开启或关闭应用级开机自启（写系统登录项/注册表/autostart 文件）
- `workspace.data_report({ workspace_id })` → `{ report }`；`PluginDataView.memory_bytes` 与运行中插件列表同源，仅 Windows 按启动前后进程树增量粗估，测不到时为 `null`
- `workspace.residual_list({ workspace_id })` → `{ report }`
- `workspace.reset_config({ workspace_id, plugin_id })` / `workspace.delete_storage` / `workspace.clear_auth` → `{ freed_bytes }`；重置配置同时向运行中实例推送默认配置
- `workspace.residual_cleanup_all({ workspace_id })` → `{ freed_bytes, plugin_count }`；同时清理残留 Weblet 的站点数据 profile
- `plugin.list({ workspace_id })` → `{ plugins }`；`PluginView` 含 `icon_data_url`（图标 data URL）、`configurable`、`open_with_workspace`、`authorized_network`、`authorized_workspace`、`code_bytes`、`data_bytes`
- `plugin.set_open_with_workspace({ workspace_id, plugin_id, open_with_workspace })` → `{ plugin }`
- `plugin.set_default_mode({ workspace_id, plugin_id, mode })` → `{ plugin }`；`mode` 为 `dock` / `solo` / `null`，Weblet 拒绝 `dock`
- `plugin.get_config({ workspace_id, plugin_id })` → `{ config, schema }`；配置按 `meta.config` 校验并降级默认值
- `plugin.set_config({ workspace_id, plugin_id, config })` → `{ config }`；校验归一化后原子写入 `.cogx/config/<plugin_id>.json`，并向运行中实例推送内部配置快照与公开 `config-change` 事件（负载 `{ changes: ["<key>", ...] }`）
- `plugin.get_readme({ workspace_id, plugin_id })` → `{ readme }`；`readme` 为 `{ format: "markdown" | "html", content }` 或 `null`
- `plugin.delete({ workspace_id, plugin_id })` → `{ removed }`；仅私有插件且未运行时允许，源码先快照到 `backups/<plugin_id>/<时间戳>_<版本>/` 并更新 `index.json`，数据、配置与授权保留，并清理站点数据 profile
- `backup.list({ workspace_id?, plugin_id? })` → `{ backups }`；返回 `PluginBackupView`（`workspace_id`、`plugin_id`、`name`、`timestamp_ms`、`version`、`size_bytes`、`plugin_running`），不要求工作区已打开；控制中心可查全部，工作区窗口只能查本工作区
- `backup.restore({ workspace_id, plugin_id, name })` → `{ restored }`；仅私有插件且未运行时允许；当前有源码时先快照当前版本再替换为目标快照，`plugins.json` 条目缺失时按“已收藏、禁用”补回，工作区未打开时也能直接按磁盘备份回退
- `backup.cleanup({ workspace_id, plugin_id, keep_count?, older_than_days? })` → `{ deleted_backups, freed_bytes }`；`keep_count` 保留最新 N 份、`older_than_days` 清理 N 天前的快照，两项至少给一项且都须大于 0，清理后重写 `index.json`
- `plugin.open_source_dir({ workspace_id, plugin_id })` → `{ ok }`；仅私有插件可调用
- `plugin.clear_site_data({ workspace_id, plugin_id })` → `{ cleared }`；仅 Weblet 可调用，先结束运行实例再清理站点数据 profile（无窗口层的环境返回 false）
- `plugin.set_favorite({ workspace_id, plugin_id, favorited })` / `plugin.set_enabled({ workspace_id, plugin_id, enabled })` / `plugin.set_auto_reload({ workspace_id, plugin_id, auto_reload })` / `plugin.open({ workspace_id, plugin_id })` / `plugin.close({ workspace_id, plugin_id })` → `{ plugin }`；`source=built-in` 的内置插件无需收藏即可启用/禁用和打开，仅 `plugins.json` 持久化收藏与禁用覆盖记录
- `plugin.set_navbar({ workspace_id, plugin_id, navbar })` → `{ plugin }`；写入 `plugins.json` 的导航栏用户覆盖值（`PluginView.navbar` 返回合并后的有效值：用户覆盖优先，其次 Weblet 默认开启，一般插件取 `meta.navbar`），对运行中的页面即时推送挂载或卸载，也作用于之后加载的页面
- `plugin.open` 统一走 Rust 唤醒：未运行按配置默认形态启动；已运行且由分屏预设启动时聚焦承载该插件的预设页面；启动失败弹宿主通知窗说明原因。`PluginView` 新增 `is_weblet`、`running_mode`、`running_preset_id`
- `plugin.clone({ workspace_id, plugin_id, copy_data? })` → `{ plugin }`；复制源码并追号成 `local.<新插件名>`，默认收藏且禁用；`copy_data` 默认 `false`，为 `true` 时附加复制 `.cogx/storage/<原插件标识>/` 到新标识目录，授权、配置、窗口状态与 Weblet 站点数据不继承；`source=built-in` 的内置插件拒绝克隆
- `plugin.running_list({ workspace_id })` → `{ plugins }`；返回运行中的 `RunningPluginView`（`plugin_id`、`title`、`mode`、`is_weblet`、`state`、`started_at`、`preset_id`、`solo_window`、`devtools_open`、`memory_bytes`），Dock 形态的 `solo_window` 为 `null`；`memory_bytes` 仅 Windows 按启动前后进程树增量粗估，其他平台或尚未采样时为 `null`
- `plugin.set_window_appearance({ workspace_id, plugin_id, always_on_top?, click_through?, frame?, opacity?, background_color? })` → `{ plugin }`；只对 Solo/Weblet 生效，局部更新 `state/<plugin_id>.json` 的 `solo_window` 并实时应用到窗口；`opacity` 限 0.1–1.0，`background_color` 接受 `#RRGGBB` 或 `null` 清空，Weblet 忽略 `frame` 并固定系统边框
- `plugin.switch_mode({ workspace_id, plugin_id, mode })` → `{ plugin }`；`mode` 为 `solo` / `dock`，保留令牌重启并先关旧展示面，Weblet 只能为 `solo`；新形态启动失败不回滚，弹一次宿主通知窗并记日志
- `plugin.center_window({ workspace_id, plugin_id })` → `{ plugin }`；把 Solo/Weblet 窗口拉回主显示器中央并写回落盘位置
- `plugin.set_window_devtools({ workspace_id, plugin_id, open })` → `{ plugin }`；只对 Solo/Weblet 窗口控制开发者工具开关，Dock 返回 `NOT_SUPPORTED`
- `preset.list({ workspace_id })` → `{ presets }`；返回预设配置与运行状态（`running`、`running_place: embedded | window | null`）
- `preset.save({ workspace_id, preset })` → `{ preset }`；`preset_id` 为空时新建并分配 `p-xx`；校验普通槽数量与布局一致、同一预设内插件不重复、Weblet 只能进 Solo 槽
- `preset.delete({ workspace_id, preset_id })` → `{ removed }`；关闭独立预设窗、撤销能力令牌并清除插件预设归属
- `preset.open({ workspace_id, preset_id })` → `{ preset }`；未打开时按 `mode` 建立承载位置（`dock` 寄主窗、`solo` 独立预设窗）并按普通槽从左到右从上到下、再 Solo 槽的顺序批量启动，已打开时聚焦现有视口
- `preset.reopen_slot({ workspace_id, preset_id, plugin_id })` → `{ plugin }`；插件已在别处运行时弹确认窗，确认后保留原令牌、从磁盘重载数据并原地更新令牌表形态与承载窗口后重启
- `dock.get({ workspace_id })` → `{ dock }`；读取 `.cogx/dock.json`（`detached`、`edge`、`items`、`hidden`；`hidden` 为被隐藏图标集合，不影响 `items` 排序）
- `dock.save({ workspace_id, dock })` → `{ dock }`；过滤非法与重复的排序项与隐藏项后落盘，`detached` 变化时拆出或收回独立 `dock.html` 窗口并更新程序坞能力令牌形态
- `plugin.prepare_staging({ staging_id })` → `{ staging_id, source_name, candidates }`
- `plugin.import_staging({ workspace_id, staging_ids })` → `{ outcomes }`
- `plugin.import_clipboard({ workspace_id, html, name? })` → `{ outcome }`
- `permission.get({ workspace_id, plugin_id })` → `{ record, declared }`
- `permission.list_dirs({ workspace_id, path? })` → `{ dirs }`
- `permission.set_network({ workspace_id, plugin_id, host, allowed })` / `permission.set_workspace({ workspace_id, plugin_id, access, path, allowed })` / `permission.set_quota({ workspace_id, plugin_id, quota_mb })` → `{ record }`
- `trash.list({ workspace_id })` → `{ entries, size_bytes, warn_bytes }`
- `trash.soft_delete({ workspace_id, path })` / `trash.restore({ workspace_id, trash_name })` → `{ entry }`
- `trash.purge({ workspace_id, trash_name })` → `{ removed }`
- `trash.empty({ workspace_id })` → `{ removed }`
- `log.query({ log_type?, levels?, workspace_id?, plugin_id?, offset?, limit? })` → `LogQueryResult`
- `log.export({ log_type?, levels?, workspace_id?, plugin_id? })` → `LogExportResult`
- `log.cleanup({ log_type?, before_date?, from_date?, to_date? })` → `LogCleanupResult`
- `cache.list` → `{ report }`
- `cache.clean({ staging_ids, clear_all? })` → `{ removed_sessions, freed_bytes }`
- `settings.get` → `{ settings }`；`GlobalSettings` 含 `startup_mode`、`batch_startup_enabled`、`language`（`zh-cn` / `en` / `null`）、`exit_mode` 与 `network_proxy`（`null` 表示直连）
- `settings.set({ startup_mode?, batch_startup_enabled?, exit_mode? })` → `{ settings }`；`exit_mode` 为 `keep_in_tray`（默认）或 `quit_on_last_window`；网络代理由 `system.proxy_set` 读写
- `language.get` → `{ language }`；返回 Rust 存储的当前界面语言（`zh-cn` / `en` / `null`），尚未设置时为 `null`
- `language.set({ language })` → `{ language }`；仅控制中心可调用；只接受 `zh-cn` 或 `en`，写盘后向全部宿主窗口广播 `language-changed`，并向运行中插件推送 `instance-change`（`{ changes: ["language"], language }`）
- `ui.set_labels(UiLabels)` → `{ ok }`；保存前端下发的原生文案（托盘菜单与窗口标题模板），立即重建托盘并刷新 Rust 创建的窗口标题；字段与 `frontend/shared/types/UiLabels.ts` 一致，`{name}` / `{title}` 为占位符
- `source.mount_list` → `{ sources }`
- `source.mount_register({ path })` / `source.mount_rescan({ source_id })` → `{ source }`
- `source.mount_remove({ source_id })` → `{ removed }`
- `notify.click({ notification_id })` / `notify.dismiss({ notification_id })` → `{ ok }`
- `confirm.respond({ request_id, confirmed })` → `{ resolved }`
- `fault.resolve({ fault_id, action })` → `{ resolved }`；仅故障弹窗令牌可调用，`action` 为 `restart`（保留令牌重启）、`terminate`（终止运行）或 `dismiss`（按误报忽略）；已处理或失效编号返回 `resolved: false`
- `permission.open_center({ workspace_id, plugin_id })` → `{ ok }`；仅授权提示窗可调用；发出 `settings-open` 并聚焦控制中心对应插件授权页，随后关闭当前授权提示窗
- `auth.dismiss` → `{ ok }`；仅授权提示窗可调用；关闭当前授权提示窗
- `internal.open_devtools({ window_label? })` → `{ ok }`
- `dialog.pick_directory({ title? })` → `{ path }`
- `dialog.native_alert({ title?, message, level? })` → `{ ok }`；弹出系统原生消息框，`level` 为 `info` / `warning` / `error`，不依赖 WebView；启动系统版本检测与渲染崩溃提示共用同一底层封装

请求与返回字段的具体类型由 `crates/core/src/contract/` 生成到 `frontend/shared/types/`，以生成类型为准。

状态变更类宿主方法（工作区、插件、权限与配额、预设、程序坞、回收站管理）成功执行后写系统审计日志；调用方错误（`INVALID_ARGUMENT`、`PERMISSION_DENIED`、`NOT_FOUND`、`NOT_SUPPORTED`、`TOO_LARGE`、`TOO_MANY`、`RATE_LIMITED`）记 `warn`，系统与环境故障（`INTERNAL`、`NETWORK_ERROR`、`TIMEOUT`、`DISCONNECTED`）记 `error`。

## 推送事件

`HostApi.onPush(handler)` 的 `event` 参数收窄为 `HostPushEvent`（`frontend/host-api/src/host-types.ts`），负载 `data` 仍为 JSON。

- `workspaces-changed`：工作区列表或状态变化。
- `plugins-changed`：某工作区的插件状态、运行形态或 Solo 窗口外观变化。
- `presets-changed`：某工作区的分屏预设配置或运行状态变化。
- `dock-changed`：某工作区的程序坞配置或形态变化。
- `preset-focus`：工作区主窗收到后切换到 `{ workspace_id, preset_id }` 对应的嵌入分屏预设视图。
- `settings-open`：控制中心收到后切到 `{ workspace_id, plugin_id, panel }` 对应工作区的「插件管理」并高亮目标插件卡片；控制中心尚未连接时宿主会暂存一次，待连接后补发。
- `permissions-changed`：某插件的授权变化。
- `import-progress`：导入进度变化。
- `language-changed`：宿主界面语言切换，负载 `{ language: "zh-cn" | "en" }`；仅宿主窗口接收，插件侧改为接收 `instance-change`。
- `plugin-rate-limit`：插件触发 notify 频率上限，控制中心弹一次提示并可禁用插件；负载 `{ workspace_id, plugin_id, method }`；控制中心尚未连接时宿主会暂存，待连接后补发。

## 源码上传 HTTP 端点

以下端点不经过 WS，请求需要 `Authorization: Bearer <宿主窗口令牌>`；请求必须落在宿主域 `cogx.localhost`，令牌必须是任一有效宿主窗口令牌（插件域直接 404，无令牌或非法令牌 401）：

- `POST /__cogxapi/import/upload?kind=zip|html&name=<源名>`：单文件流式上传，返回 `{ staging_id, status }`。
- `POST /__cogxapi/import/begin?name=<文件夹名>`：开始文件夹上传，返回 `{ staging_id }`。
- `PUT /__cogxapi/import/file?staging_id=<id>&path=<相对路径>`：写入文件夹内单个文件，返回 `{ staging_id, size_bytes, file_count }`。
