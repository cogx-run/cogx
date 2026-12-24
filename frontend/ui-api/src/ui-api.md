# ui-api.md

**受众**：CogX 宿主前端维护者，以及后续重写 UI 层的人。

**范围**：ui-api 的传输约定、窗口作用域、命名空间方法表、推送事件与上传端点；方法契约以 `crates/core/src/contract/host_api/` 与 `src-tauri/src/host/` 为准，类型由 typegen 生成到 `frontend/shared/types`。

**目的**：统一宿主前端与 Rust 的调用方式。TS 客户端 `frontend/ui-api` 按 Rust 域组织为命名空间对象，wire 方法名统一为 `域.动作`（如 `plugin.runtime.window.update` → `api.plugin.runtime.window.update()`）。

## 入口与传输

- 宿主页面通过 `createHostClient()` 读取 `#cogx-bootstrap`，拿到 `bootstrap`（`token`、`ws_url`、`language`）、`transport` 与 `api`；业务代码只调用 `client.api.<域>.<方法>`，不直接操作 `WebSocket` 或裸写 `invoke` / `listen`。
- 所有宿主窗口共用 WS 端点 `ws://cogx.localhost:<端口>/__plugin_api/ws`，只收发二进制帧：`[版本 u8][类型 u8][头长度 u32 大端][UTF-8 JSON 头][可选原始载荷]`；文本帧直接忽略并记警告。
- 请求头：`{ id, token, method, params }`。
- 响应头：`{ id, ok: true, result }` 或 `{ id, ok: false, error: { code, message } }`。
- 推送头：`{ event, sender, data, binary }`；宿主推送的 `sender` 固定为 `"CogX"`；`binary` 为 `true` 时 `data` 为 `null`，原始载荷在帧载荷区。
- 所有通信字段统一 snake_case；错误结构统一为 `{ code, message }`。
- 本地文件读取走插件域无状态 HTTP 静态资源服务，不走宿主 API。
- 源码导入的文件字节走宿主域上传端点：单文件 `POST /__plugin_api/import/upload`、目录会话 `POST /__plugin_api/import/begin`、目录内单文件 `PUT /__plugin_api/import/file`，请求头携带有效宿主窗口令牌；上传只写暂存目录，导入由 `plugin.import.commit` 完成。

## 窗口作用域

作用域规则来自 `HOST_METHODS` 描述表，由 `HostScope::check_method` 统一校验；未登记方法返回 `NOT_SUPPORTED`，越权返回 `PERMISSION_DENIED`。

- **控制中心**：可调用全部宿主方法，接收全部推送。
- **工作区窗口**（`workspace.html`、`dock.html`、`presets.html`）：只允许本工作区的方法；`workspace_id` 必填的方法必须与自身工作区一致，可选方法携带时也必须一致。可调用 `workspace.list/open`、`data.report/residuals/cleanup`、`plugin.list/update/open/close/clone`、`plugin.import.*`、`plugin.runtime.*`、`backup.*`、`preset.*`、`dock.*`、`permission.get/list_dirs/update`、`trash.*`、`dialog.pick_directory`、`ui.get_language`、`ui.set_labels`、`ui.open_devtools`、`dialog.native_alert`。
- **通知卡窗**：只能调用 `dialog.notify_ack`（`notification_id` 必须匹配自身）以及 `ui.get_language`、`ui.set_labels`、`ui.open_devtools`、`dialog.native_alert`。
- **确认浮窗**：只能调用 `dialog.confirm_respond`（`request_id` 必须匹配自身）以及同一组通用方法。
- **故障弹窗**：只能调用 `dialog.fault_resolve`（`fault_id` 必须匹配自身）以及同一组通用方法。
- **授权提示窗**：只能调用 `dialog.permission_open_center`（`workspace_id` 与 `plugin_id` 必须匹配自身）、`dialog.auth_dismiss` 以及同一组通用方法。
- `ui.open_devtools` 的 `window_label` 必填；携带时不能为空，且必须与当前窗口标签一致。

## 方法表

TS 命名空间对象与 wire 方法一一对应：`api.workspace.list()` 对应 `workspace.list`，`api.plugin.runtime.window.update()` 对应 `plugin.runtime.window.update`。

### workspace

- `workspace.list` → `{ workspaces }`；工作区窗口只返回本工作区。
- `workspace.register({ path, name?, open_on_startup? })` → `{ workspace }`
- `workspace.update({ workspace_id, name?, open_on_startup?, clear_auth_on_update?, external_editor? })` → `{ workspace }`；至少传一个字段，否则 `INVALID_ARGUMENT`。
- `workspace.open({ workspace_id })` → `{ workspace }`
- `workspace.close({ workspace_id })` → `{ workspace }`
- `workspace.unregister({ workspace_id })` → `{ workspace }`
- `workspace.move({ workspace_id, path })` → `{ workspace }`
- `workspace.relocate({ workspace_id, path })` → `{ workspace }`
- `workspace.reorder({ workspace_ids })` → `{ workspaces }`
- `workspace.open_dir({ workspace_id })` → `{ ok }`
- `workspace.open_editor({ workspace_id })` → `{ ok }`

### data

- `data.report({ workspace_id })` → `{ report }`
- `data.residuals({ workspace_id })` → `{ report }`
- `data.cleanup({ workspace_id, plugin_id?, target })` → `{ freed_bytes, plugin_count }`；`target` 为 `config` / `storage` / `auth` / `all`。前三个必须带 `plugin_id`，`all` 忽略 `plugin_id`。
- `data.clear_site_data({ workspace_id, plugin_id })` → `{ cleared }`；非 Weblet 返回 `NOT_SUPPORTED`。

### plugin

- `plugin.list({ workspace_id })` → `{ plugins }`
- `plugin.update({ workspace_id, plugin_id, patch })` → `{ plugin }`（`PluginView`）；`patch` 可含 `favorited`、`enabled`、`auto_reload`、`navbar`、`open_with_workspace`、`default_mode`、`clear_default_mode`；未传任何字段时返回当前视图。
- `plugin.config.get({ workspace_id, plugin_id })` → `{ config, schema }`
- `plugin.config.set({ workspace_id, plugin_id, config })` → `{ config }`
- `plugin.readme({ workspace_id, plugin_id })` → `{ readme }`
- `plugin.open({ workspace_id, plugin_id })` → `{ plugin }`
- `plugin.close({ workspace_id, plugin_id })` → `{ plugin }`
- `plugin.delete({ workspace_id, plugin_id })` → `{ removed }`；只删私有插件源码，数据保留。
- `plugin.clone({ workspace_id, plugin_id, copy_data? })` → `{ plugin }`
- `plugin.open_source_dir({ workspace_id, plugin_id })` → `{ ok }`

### plugin.import

- `plugin.import.prepare({ staging_id })` → `{ staging_id, source_name, candidates }`
- `plugin.import.commit({ workspace_id, staging_ids })` → `{ outcomes }`
- `plugin.import.clipboard({ workspace_id, html, name? })` → `{ outcome }`

### plugin.runtime

- `plugin.runtime.list({ workspace_id })` → `{ plugins }`
- `plugin.runtime.window.update({ workspace_id, plugin_id, always_on_top?, click_through?, frame?, opacity?, background_color? })` → `{ plugin }`（`RunningPluginView`）
- `plugin.runtime.window.switch_mode({ workspace_id, plugin_id, mode })` → `{ plugin }`（`PluginView`）
- `plugin.runtime.window.center({ workspace_id, plugin_id })` → `{ plugin }`（`RunningPluginView`）
- `plugin.runtime.window.devtools({ workspace_id, plugin_id, open })` → `{ plugin }`（`RunningPluginView`）

### backup / preset / dock

- `backup.list({ workspace_id?, plugin_id? })` → `{ backups }`
- `backup.restore({ workspace_id, plugin_id, name })` → `{ restored }`
- `backup.cleanup({ workspace_id, plugin_id, keep_count?, older_than_days? })` → `{ deleted_backups, freed_bytes }`
- `preset.list({ workspace_id })` → `{ presets }`
- `preset.save({ workspace_id, preset })` → `{ preset }`
- `preset.delete({ workspace_id, preset_id })` → `{ removed }`
- `preset.open({ workspace_id, preset_id })` → `{ preset }`
- `preset.reopen_slot({ workspace_id, preset_id, plugin_id })` → `{ plugin }`
- `dock.get({ workspace_id })` → `{ dock }`
- `dock.save({ workspace_id, dock })` → `{ dock }`

### permission / trash

- `permission.get({ workspace_id, plugin_id })` → `{ record, declared }`
- `permission.list_dirs({ workspace_id, path? })` → `{ dirs }`
- `permission.update({ workspace_id, plugin_id, network?, workspace?, quota_mb? })` → `{ record }`；`network` 为 `{ host, allowed }`，`workspace` 为 `{ access, path, allowed }`，可一次更新多项；未传任何变更字段时返回当前记录。
- `trash.list({ workspace_id })` → `{ entries, size_bytes, warn_bytes }`
- `trash.soft_delete({ workspace_id, path })` → `{ entry }`
- `trash.restore({ workspace_id, trash_name })` → `{ entry }`
- `trash.purge({ workspace_id, trash_name })` → `{ removed }`
- `trash.empty({ workspace_id })` → `{ removed }`

### log / cache / settings

- `log.query({ log_type?, levels?, workspace_id?, plugin_id?, offset?, limit? })` → `{ entries, has_more }`
- `log.export({ log_type?, levels?, workspace_id?, plugin_id? })` → `{ path, count, bytes }`
- `log.cleanup({ log_type?, before_date?, from_date?, to_date? })` → `{ deleted_files, freed_bytes }`
- `cache.list` → `{ report }`
- `cache.clean({ staging_ids?, clear_all? })` → `{ removed_sessions, freed_bytes }`；两者至少给一项。
- `settings.get` → `{ settings }`
- `settings.set({ startup_mode?, batch_startup_enabled?, exit_mode?, network_proxy? })` → `{ settings }`；字段缺省保持不变，`network_proxy` 传 `null` 清除代理。

### system / source

- `system.autostart.get` → `{ enabled }`
- `system.autostart.set({ enabled })` → `{ enabled }`
- `source.mount.list` → `{ sources }`
- `source.mount.register({ path })` → `{ source }`
- `source.mount.rescan({ source_id })` → `{ source }`
- `source.mount.remove({ source_id })` → `{ removed }`

### ui

- `ui.get_language` → `{ language }`；尚未设置时为 `null`。
- `ui.set_language({ language })` → `{ language }`；仅控制中心。
- `ui.set_labels({ ...UiLabels 字段 })` → `{ ok }`；`UiLabels` 字段平铺在顶层。
- `ui.open_devtools({ window_label })` → `{ ok }`；`window_label` 必填。
- `ui.list` → `{ uis }`（`UiView[]`）；仅控制中心。
- `ui.set({ ui_id })` → `{ ok }`；仅控制中心，切换 UI 会清空所有主题并重载所有窗口，失败时弹系统提示并回落内置 UI。
- `ui.readme({ ui_id })` → `{ readme }`；读取 UI 的 `#cogx-readme`，缺失为 `null`。

### theme

- `theme.list({ workspace_id? })` → `{ themes }`（`ThemeView[]`）；不带 `workspace_id` 为控制中心视角，只含内置与全局主题；带 `workspace_id` 时追加该工作区私有主题。
- `theme.set({ theme, workspace_id? })` → `{ ok }`；空字符串表示清空主题；校验主题存在且与当前 UI 兼容。
- `theme.readme({ theme_id, workspace_id? })` → `{ readme }`；读取主题 `meta.json` 声明的说明书，缺失为 `null`。
- `theme.clone({ workspace_id, theme_id })` → `{ theme }`；克隆内置或全局主题为工作区私有主题，来源变为 `local`。
- `theme.delete({ theme_id, workspace_id? })` → `{ ok }`；删除前自动备份并清空引用它的主题选择；内置主题不可删除。

### dialog

- `dialog.pick_directory({ title? })` → `{ path }`；取消返回 `null`。
- `dialog.native_alert({ title?, message, level? })` → `{ ok }`
- `dialog.notify_ack({ notification_id, action })` → `{ ok }`；`action` 为 `click` / `dismiss`。
- `dialog.confirm_respond({ request_id, confirmed })` → `{ resolved }`
- `dialog.fault_resolve({ fault_id, action })` → `{ resolved }`；`action` 为 `restart` / `terminate` / `dismiss`。
- `dialog.auth_dismiss` → `{ ok }`
- `dialog.permission_open_center({ workspace_id, plugin_id })` → `{ ok }`；授权提示窗调用，目标必须匹配自身。

## 推送事件

- `language-changed`：界面语言变化，全部宿主窗口接收。
- `plugins-changed` / `workspaces-changed` / `permissions-changed` / `presets-changed` / `dock-changed`：按 `workspace_id` 投递给控制中心与对应工作区窗口。
- `preset-focus`：聚焦某个预设视图，按 `workspace_id` 投递。
- `import-progress`：导入进度，仅控制中心接收。
- `settings-open`：控制中心插件面板定位请求，仅控制中心接收。
- `theme-changed`：主题选择变化，`data` 为 `{ workspace_id, theme }`；按 `workspace_id` 投递给控制中心与对应工作区窗口。
- `plugin-rate-limit`：插件调用超限提示，仅控制中心接收。
- 通知卡、确认浮窗、故障弹窗、授权提示窗不接收上述工作区广播，只接收 `language-changed`。
- TS 侧统一用 `api.onPush(handler)` 注册推送处理器；同一客户端可注册多个处理器，事件名收窄为已知事件。

## 名词与概念

- **宿主域**：`cogx.localhost`，承载控制中心、工作区、Dock、预设等宿主页面。
- **窗口作用域**：由宿主窗口令牌推导的权限边界，决定可调用方法与可接收推送。
- **方法描述表**：`crates/core/src/contract/host_api/` 里的 `HOST_METHODS`，集中声明方法名、作用域类别、`workspace_id` 要求与主体校验规则。
- **命名空间对象**：TS 客户端按 Rust 域（`workspace`、`data`、`plugin`、`settings` 等）分组的强类型对象，方法名与 wire 方法一一对应。
- **主体校验**：通知/确认/故障/授权弹窗只能操作自身编号或自身工作区插件，防止跨窗口越权。
- **工作区窗口**：`workspace.html`、`dock.html`、`presets.html` 的独立窗口令牌，只能操作自身工作区。
- **契约类型**：`contract/host_api/` 里带 `#[derive(TS)]` 的请求参数结构，由 typegen 生成到 `frontend/shared/types`。
