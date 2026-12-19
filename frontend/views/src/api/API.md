# API.md

**受众**：CogX 宿主前端维护者。

**范围**：`@src/api` 客户端装配、WS 二进制帧信封、宿主方法表、窗口作用域、推送事件与上传端点。

**目的**：统一宿主前端与 Rust 的调用方式；新增或修改方法时，同步更新本文档、`host-types.ts` 与 `host.ts`。

## 入口与传输

- 宿主页面通过 `createHostClient()` 读取页面注入的 `#cogx-bootstrap`，得到 `bootstrap`、`transport`、`api`；业务代码只调用 `client.api.*`，不直接操作 `WebSocket` 或裸写 `invoke` / `listen`。
- `host-types.ts` 只声明 `HostApi` 方法表、参数与 wire 结果形状；`host.ts` 只负责参数整形与结果解包。
- 所有宿主窗口共用 WS 端点 `ws://cogx.localhost:<端口>/__cogxapi/ws`，只收发二进制帧：`[版本 u8][类型 u8][头长度 u32 大端][UTF-8 JSON 头][可选原始载荷]`。文本帧直接忽略并记警告。
- 请求头：`{ id, token, method, params }`。
- 响应头：`{ id, ok: true, result }` 或 `{ id, ok: false, error: { code, message } }`。
- 推送头：`{ event, sender, data }`。
- 所有通信字段统一 snake_case；宿主错误只有 `code`、`message`，不带 `actionUrl`。
- 本地文件读取走插件域无状态 HTTP 静态资源服务，不走宿主 API。

## 窗口作用域

- 控制中心令牌：可调用全部宿主方法，接收全部推送。
- 工作区窗口令牌（`workspace.html` / `presets.html`）：只允许本工作区的 `workspace.list/open/data_report/residual_list/reset_config/delete_storage/clear_auth/residual_cleanup_all`、`plugin.*`、`permission.*`、`trash.*`、`dialog.pick_directory`、`internal.open_devtools`；只接收本工作区事件与 `import-progress`。
- 通知/确认浮窗令牌：只能调用自身的 `notify.click` / `notify.dismiss` 或 `confirm.respond`。

## 方法与返回

- `workspace.list` → `{ workspaces }`
- `workspace.register({ path, name?, open_on_startup? })` → `{ workspace }`
- `workspace.open({ workspace_id })` / `workspace.close({ workspace_id })` / `workspace.set_open_on_startup({ workspace_id, open_on_startup })` → `{ workspace }`
- `workspace.data_report({ workspace_id })` → `{ report }`
- `workspace.residual_list({ workspace_id })` → `{ report }`
- `workspace.reset_config({ workspace_id, plugin_id })` / `workspace.delete_storage` / `workspace.clear_auth` → `{ freed_bytes }`
- `workspace.residual_cleanup_all({ workspace_id })` → `{ freed_bytes, plugin_count }`
- `plugin.list({ workspace_id })` → `{ plugins }`
- `plugin.set_favorite({ workspace_id, plugin_id, favorited })` / `plugin.set_enabled({ workspace_id, plugin_id, enabled })` / `plugin.set_auto_reload({ workspace_id, plugin_id, auto_reload })` / `plugin.open({ workspace_id, plugin_id })` / `plugin.close({ workspace_id, plugin_id })` → `{ plugin }`；`source=built-in` 的内置插件无需收藏即可启用/禁用和打开，仅 `plugins.json` 持久化收藏与禁用覆盖记录
- `plugin.clone({ workspace_id, plugin_id, copy_data? })` → `{ plugin }`；复制源码并追号成 `local.<新插件名>`，默认收藏且禁用；`copy_data` 默认 `false`，为 `true` 时附加复制 `.cogx/storage/<原插件标识>/` 到新标识目录，授权、配置、窗口状态与 Weblet 站点数据不继承；`source=built-in` 的内置插件拒绝克隆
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
- `settings.get` → `{ settings }`
- `settings.set({ startup_mode?, batch_startup_enabled? })` → `{ settings }`
- `source.mount_list` → `{ sources }`
- `source.mount_register({ path })` / `source.mount_rescan({ source_id })` → `{ source }`
- `source.mount_remove({ source_id })` → `{ removed }`
- `notify.click({ notification_id })` / `notify.dismiss({ notification_id })` → `{ ok }`
- `confirm.respond({ request_id, confirmed })` → `{ resolved }`
- `internal.open_devtools({ window_label? })` → `{ ok }`
- `dialog.pick_directory({ title? })` → `{ path }`

请求与返回字段的具体类型由 `crates/core/src/contract/` 生成到 `frontend/shared/types/`，以生成类型为准。

## 推送事件

- `workspaces-changed`：工作区列表或状态变化。
- `plugins-changed`：某工作区的插件状态变化。
- `permissions-changed`：某插件的授权变化。
- `import-progress`：导入进度变化。

## 源码上传 HTTP 端点

以下端点不经过 WS，请求需要 `Authorization: Bearer <宿主窗口令牌>`，且只接受控制中心或工作区令牌：

- `POST /__cogxapi/import/upload?kind=zip|html&name=<源名>`：单文件流式上传，返回 `{ staging_id, status }`。
- `POST /__cogxapi/import/begin?name=<文件夹名>`：开始文件夹上传，返回 `{ staging_id }`。
- `PUT /__cogxapi/import/file?staging_id=<id>&path=<相对路径>`：写入文件夹内单个文件，返回 `{ staging_id, size_bytes, file_count }`。
