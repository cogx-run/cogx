# host-modify.md

**受众**：后续重写 `frontend/views` 与 `frontend/host-api` TS 客户端的维护者。

**范围**：本轮 Rust 侧重构后 Host API 的新方法集、与旧方法的对应关系、参数形状变化与作用域调整。

**目的**：记录 Rust 侧重构后 Host API 的迁移映射；方法契约以 `crates/core/src/contract/host_api/` 为准，类型由 typegen 生成到 `frontend/shared/types`。`frontend/host-api` 与 `frontend/views` 已完成调用适配，UI 层重写时继续参考本文。

## 设计原则

- 方法名统一为 `<命名空间>.<动作>`；同一聚合内的多字段设置合并为 `update` + patch。
- 语义差异大的动作保持独立，不为减少方法数强行合并。
- 方法名、窗口作用域、`workspace_id` 要求与主体校验规则集中在 `HOST_METHODS` 描述表，不再维护第二份硬编码清单。
- 请求参数 DTO 定义在 Rust 端并导出 TS 类型；响应继续使用已有的 `WorkspaceView`、`PluginView` 等契约类型。

## 旧方法到新方法的对应

- `workspace.set_open_on_startup` / `workspace.rename` / `workspace.update_preferences` → `workspace.update`；参数合并为 `{ workspace_id, name?, open_on_startup?, clear_auth_on_update?, external_editor? }`，至少传一个字段。
- `workspace.reset_config` → `workspace.cleanup`，`target` 为 `config`。
- `workspace.delete_storage` → `workspace.cleanup`，`target` 为 `storage`。
- `workspace.clear_auth` → `workspace.cleanup`，`target` 为 `auth`。
- `workspace.residual_cleanup_all` → `workspace.cleanup`，`target` 为 `all`。
- `plugin.set_favorite` → `plugin.update`，`patch.favorited`。
- `plugin.set_enabled` → `plugin.update`，`patch.enabled`。
- `plugin.set_auto_reload` → `plugin.update`，`patch.auto_reload`。
- `plugin.set_navbar` → `plugin.update`，`patch.navbar`。
- `plugin.set_open_with_workspace` → `plugin.update`，`patch.open_with_workspace`。
- `plugin.set_default_mode` → `plugin.update`，`patch.default_mode`；清空覆盖用 `patch.clear_default_mode: true`。
- `plugin.get_config` → `plugin.config.get`。
- `plugin.set_config` → `plugin.config.set`。
- `plugin.get_readme` → `plugin.readme`。
- `plugin.set_window_appearance` → `plugin.window.update`。
- `plugin.switch_mode` → `plugin.window.switch_mode`。
- `plugin.center_window` → `plugin.window.center`。
- `plugin.set_window_devtools` → `plugin.window.devtools`。
- `plugin.prepare_staging` → `plugin.import.prepare`。
- `plugin.import_staging` → `plugin.import.commit`。
- `plugin.import_clipboard` → `plugin.import.clipboard`。
- `permission.set_network` / `permission.set_workspace` / `permission.set_quota` → `permission.update`；参数分别为 `network`、`workspace`、`quota_mb`，可一次更新多项。
- `notify.click` / `notify.dismiss` → `notify.ack`；参数 `{ notification_id, action: "click" | "dismiss" }`。
- `system.proxy_get` / `system.proxy_set` → `system.proxy.get` / `system.proxy.set`。
- `system.autostart_get` / `system.autostart_set` → `system.autostart.get` / `system.autostart.set`。
- `source.mount_list` / `source.mount_register` / `source.mount_rescan` / `source.mount_remove` → `source.mount.list` / `source.mount.register` / `source.mount.rescan` / `source.mount.remove`。
- `internal.open_devtools` → `ui.open_devtools`。

## 未改名的部分

- `workspace.list` / `register` / `open` / `close` / `unregister` / `move` / `relocate` / `reorder` / `open_dir` / `open_editor` / `data_report` / `residual_list` 保持原名。
- `plugin.list` / `open` / `close` / `delete` / `clone` / `open_source_dir` / `clear_site_data` / `running_list` 保持原名。
- `backup.*`、`preset.*`、`dock.*`、`permission.get` / `list_dirs` / `open_center`、`trash.*`、`log.*`、`cache.*`、`settings.*`、`language.*`、`ui.set_labels`、`dialog.*`、`confirm.respond`、`fault.resolve`、`auth.dismiss` 保持原名。

## 参数与返回变化

- `workspace.update` 返回 `{ workspace }`；未传任何字段返回 `INVALID_ARGUMENT`。
- `workspace.cleanup` 返回 `{ freed_bytes, plugin_count }`；单插件清理的 `plugin_count` 为 0。
- `plugin.update` 返回 `{ plugin }`；`patch` 支持 `favorited`、`enabled`、`auto_reload`、`navbar`、`open_with_workspace`、`default_mode`、`clear_default_mode`。
- `permission.update` 返回 `{ record }`；未传任何变更字段时返回当前记录。
- `notify.ack` 返回原有通知回调结果。
- 其余方法的入参与返回形状基本保持原样，只是方法名调整。

## 作用域与校验变化

- 方法作用域不再写在 `host_scope.rs` 的硬编码列表里，而是由 `HOST_METHODS` 描述表决定；新增方法只改描述表与分发处理器。
- 未登记方法返回 `NOT_SUPPORTED`；窗口作用域不允许、跨工作区、跨弹窗主体返回 `PERMISSION_DENIED`。
- 工作区窗口调用 `workspace.update`、`workspace.close`、`workspace.unregister`、`workspace.move`、`workspace.relocate`、`workspace.reorder`、`workspace.open_dir`、`workspace.open_editor`、`plugin.config.*`、`plugin.readme`、`plugin.delete`、`plugin.open_source_dir`、`plugin.clear_site_data`、`settings.*`、`system.*`、`source.*`、`log.*`、`cache.*`、`language.set` 仍会被拒绝；这些属于控制中心或平台级动作。
- 通知、确认、故障、授权提示窗只能调用自身回调和通用方法（`language.get`、`ui.set_labels`、`dialog.native_alert`、`ui.open_devtools`）；`ui.open_devtools` 携带 `window_label` 时必须与当前窗口一致。

## 契约与类型

- 方法描述表与请求参数 DTO 位于 `crates/core/src/contract/host_api/`。
- 已定义并由 typegen 导出的请求类型：`WorkspaceUpdateParams`、`WorkspaceCleanupParams`、`WorkspaceCleanupTarget`、`PluginUpdateParams`、`PluginUpdatePatch`、`PluginConfigSetParams`、`PluginWindowUpdateParams`、`PermissionUpdateParams`、`PermissionNetworkPatch`、`PermissionWorkspacePatch`、`NotifyAckParams`、`NotifyAckAction`、`SystemProxySetParams`、`SystemAutostartSetParams`、`SourceMountRegisterParams`、`SourceMountIdParams`。
- 响应类型继续复用 `contract/host.rs`、`contract/workspace.rs`、`contract/plugin.rs` 等已有 DTO。
- 运行 `bun run typegen` 后生成到 `frontend/shared/types`；UI 重写时直接引用生成类型，不再手写重复接口。

## UI 重写时的建议

- 先按 `host-api.md` 的方法表重建 `HostApi` 接口与 `host.ts` 调用封装，再逐页替换 `frontend/views`。
- 优先使用合并后的 `update` 方法，减少一次性 setters；列表类页面用 `plugin.update` / `workspace.update` 的 patch 形状。
- 弹窗类页面（通知、确认、故障、授权）统一使用 `notify.ack` / `confirm.respond` / `fault.resolve` / `permission.open_center` / `auth.dismiss`。
- 新 UI 需要新增宿主能力时，先在 `HOST_METHODS` 登记方法描述与作用域，再补分发处理器与契约类型，最后同步 `host-api.md`。
