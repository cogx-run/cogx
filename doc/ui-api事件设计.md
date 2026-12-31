# ui-api 事件设计

**受众**：CogX 宿主前端维护者、Rust 分发层维护者，以及后续接入的 CLI、DeepLink 与 AI 调用方。

**范围**：ui-api 从"宿主方法表"改为"事件表"的设计约定、事件命名、信封格式、业务域与 UI 域划分、类型收紧方式与旧接口映射。

**目的**：让 CogX 的所有能力都以事件表达——UI 通过事件操控 CogX，CLI、DeepLink 与 AI 也通过同一批事件在无 UI 的情况下完成同样的操作；同时借助 Rust 枚举与生成的 TypeScript 映射，把"拼错事件名只能运行时发现"的风险收回到编译期。本文已落地；实现约定与逐事件说明以 `frontend/ui-api/src/ui-api.md` 为准，本文件保留设计约定与旧接口映射表。

---

# 总则

- **一切皆事件**。一次调用就是一个事件；一次推送也是一个事件。请求与推送共用同一套命名与信封，只有方向不同。
- **业务与 UI 剥离**。事件按 `surface` 分为两类：`business` 是产品能力，不依赖任何窗口即可执行；`ui` 是宿主窗口自己的交互动作（窗口按钮、弹窗、导航定位），只服务宿主界面。CLI、DeepLink、AI 只允许调用 `business` 事件。
- **事件名只有两段**：`<域>.<动作>`，全小写 snake_case。不再出现三级命名空间（原 `plugin.window.update`、`workspace.files.list`、`system.autostart.get` 全部压平）。
- **动作词表固定**：`list`、`get`、`create`、`update`、`delete`、`save`、`open`、`close`、`run`、`stop`、`scan`、`select`、`reveal`、`export`、`cleanup`、`copy`、`clear`、`launch` 等；同一语义在所有域用同一个词（"读单条"一律 `get`，不再混用 `detail`；"软删"一律 `delete`，不再出现 `soft_delete`；"重新扫描"一律 `scan`，不再出现 `rescan`）。
- **单一真相在 Rust**：事件名、入参类型、出参类型、`surface`、权限、限流、摘要只在 `crates/core/src/contract` 定义一次；TypeScript 的类型映射与命名空间封装全部由它生成，禁止手写第二份。
- **编译期可发现**：事件名拼错、参数缺字段、返回类型对不上，必须在 Rust 编译期或 `vue-tsc` 阶段报错，不允许拖到运行时。

---

# 信封与传输

沿用现有宿主 WS 端点与二进制帧格式（`[版本 u8][类型 u8][头长度 u32 大端][UTF-8 JSON 头][可选原始载荷]`），只改 JSON 头的字段名。

- 请求头：`{ "id": "…", "token": "…", "event": "workspace.create", "data": { … } }`（原 `method` / `params` 改为 `event` / `data`）。
- 成功响应：`{ "id": "…", "ok": true, "data": { … } }`（原 `result` 改为 `data`）。
- 失败响应：`{ "id": "…", "ok": false, "error": { "code": "…", "message": "…" } }`（不变）。
- 推送头：`{ "event": "plugin.changed", "sender": "CogX", "data": { … }, "binary": false }`（不变）。
- 未知事件：Rust 端解码 `HostRequest` 失败时统一映射为 `NOT_SUPPORTED`，消息里带原始事件名；入参字段错误映射为 `INVALID_ARGUMENT` 并带字段路径。
- 参数与响应字段统一 snake_case；错误码仍为十一个标准错误码。

---

# 类型收紧

## Rust 端：一个带标签枚举

```rust
// 事件名的唯一写法：变体名决定 wire 名，不再维护第二张字符串表。
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "event", content = "data")]
pub enum HostRequest {
    #[serde(rename = "workspace.create")]
    WorkspaceCreate(WorkspaceCreateParams),
    #[serde(rename = "workspace.list")]
    WorkspaceList(WorkspaceListParams),
    // …每个事件一个变体，携带自己的入参类型
}
```

- 分发层对 `HostRequest` 做穷尽 `match`：漏掉任何一个事件变体，**编译不过**；每个处理器直接拿到强类型入参，不需要在处理器里再 `parse_params`。
- 每个事件在 `HOST_EVENTS` 表里登记一次：`name`、`surface`（`business` / `ui`）、`summary`、`data_type`（入参类型名）与 `result_type`（返回类型名）；typegen 据此生成 TS 类型映射。事件名唯一性与表内字段非空由单元测试断言，未知事件与字段错误由分发层映射为标准错误。
- 推送事件名由 Rust 常量表 `HOST_PUSH_EVENTS` 生成到 `frontend/shared/types/events.ts`，前端运行期按该白名单过滤；推送载荷类型集中在 `frontend/ui-api/src/host-events.ts` 的 `HostPushMap`，与 Rust 推送点保持同步。

## TypeScript 端：生成的映射 + 强类型入口

- typegen 从 Rust 事件表生成 `frontend/shared/types/host_events.ts`：`HostEventMap`（事件名 → `{ data, result }`）、`HOST_EVENT_NAMES`、`UI_EVENT_NAMES` 与 `BUSINESS_EVENT_NAMES`；推送载荷类型 `HostPushMap` 在 `frontend/ui-api/src/host-events.ts` 维护，并用编译期断言与生成的 `HOST_PUSH_EVENTS` 对齐。
- 客户端只暴露两个入口：
  - `emit<K extends keyof HostEventMap>(event: K, data: HostEventMap[K]["data"]): Promise<HostEventMap[K]["result"]>`
  - `on<K extends keyof HostPushMap>(event: K, handler: (data: HostPushMap[K]) => void): () => void`
- 在其上由 `routes.ts` 声明两段式路由表、`host.ts` 装配命名空间薄封装 `client.api.<域>.<动作>(…)`（例如 `client.api.workspace.create({...})`），实现只有一行 `emit("workspace.create", …)`；`coverage.test.ts` 校验路由覆盖 `HOST_EVENT_NAMES`。UI 业务代码只写函数调用，不写事件名字符串；`emit` 留给 CLI 桥、单测与通用调用方。
- 生成物里同时导出 `HOST_EVENT_NAMES`（全部事件名）、`UI_EVENT_NAMES`（`surface = ui` 的事件名）与 `BUSINESS_EVENT_NAMES`，供测试与外部工具使用。
- 校验：`bun run check` 跑前端单测时，`ui-api/src/coverage.test.ts` 校验路由表与 `HOST_EVENT_NAMES` 完全一致，并扫描 `ui-origin/src` 运行时代码不得出现宿主事件名字符串；`host_events.ts` 由 Rust 事件表生成，`HostEventMap` 的键集合天然与 `HOST_EVENT_NAMES` 一致。

---

# 响应约定

- **列表**：所有列表事件以 `items: T[]` 承载结果，不再用各域自己的复数资源键；分页列表同时返回 `page`、`page_size`、`total`、`has_more`，查询参数使用 `page`（从 1 开始，缺省 1）、`page_size`（缺省 30，上限 200）、`search`、`sort`、`order` 与各域筛选字段；域内必要元数据（如 `plugin.list` 的 `sources`、`category_counts`，`theme.list` 的 `base_preview`，`launcher.list` 的 `hidden`、`scanned`）保留为同级字段；不分页的列表（`file.list`、`file.search`、`launcher.list`、`wallpaper.*`、`tab.*`）只返回 `items` 与必要的域内字段。
- **单条**：`get`、`create`、`update`、`save` 等返回资源本体（对象或 `null` 视语义而定），不再包一层 `{ workspace: … }`；带说明书的详情接口返回资源加 `readme` 的详情结构。
- **动作**：没有返回值的动作返回 `{ ok: true }`；有最小结果的（如 `scan` 返回扫描条数）在事件条目里写明。
- **错误**：统一 `{ code, message }`。
- 列表、筛选、排序、分页仍完全由 Rust 执行；前端不做二次过滤。

---

# 事件目录

完整字段级契约以 `crates/core/src/contract/host_api/` 为准，本节只固定事件名与职责。带 ★ 的为相对旧接口的拆分、合并或改名重点。

## 业务域（surface = business，无 UI 可调用）

### workspace

- `workspace.list`：分页列出已登记工作区与打开状态。
- `workspace.get`：读取单个工作区登记记录、打开状态与偏好。
- `workspace.check_path`：校验目录能否登记，只校验不落盘。
- `workspace.create`：登记或创建新工作区并初始化 `.cogx/`。
- `workspace.update`：更新工作区名称与偏好，只改传入字段。
- `workspace.delete`：注销登记并回收短 ID，磁盘目录保留。
- `workspace.open`：打开或聚焦工作区主窗并恢复运行环境。
- `workspace.close`：关闭工作区主窗，`stop_plugins` 为真时联动关闭全部插件。
- `workspace.move`：移动工作区目录并更新索引。
- `workspace.relocate`：把失效工作区重新定位到已有目录。
- `workspace.reorder`：调整工作区列表顺序。
- `workspace.open_dir`：用工作区配置的启动器同时打开目录。

### file（★ 原 `workspace.files.*` 独立成域）

- `file.list`：列出工作区目录内容。
- `file.read`：只读预览工作区文件。
- `file.search`：搜索工作区文件名与文本内容。
- `file.open`：由 Rust 解析文件处理器并打开文件标签页。
- `file.open_with`：用指定启动器或系统默认程序打开文件。
- `file.reveal`：在系统文件管理器中显示并选中文件。

### plugin

- `plugin.list`：列出工作区插件资源（分页、搜索、筛选、排序）。
- `plugin.get`：读取单个插件资源与说明书。
- `plugin.update`：合并更新插件登记项（添加/启用/默认形态/导航栏/自动重载等补丁）。
- `plugin.delete`：删除私有插件源码。
- `plugin.clone`：克隆插件为新的私有插件，可选连同数据复制。
- `plugin.run`：按目标模式运行、聚焦或切换插件。
- `plugin.close`：关闭插件实例。
- `plugin.restart`：按当前或指定形态彻底重启插件实例。
- `plugin.reveal` ★（原 `plugin.open_source_dir`）：在系统文件管理器中打开插件源码目录。
- `plugin.get_config` ★（原 `plugin.config.get`）：读取插件配置生效值与 schema。
- `plugin.save_config` ★（原 `plugin.config.save`）：保存插件配置。

### instance（★ 原 `plugin.instances.list` 与 `plugin.window.*` 合并成域）

- `instance.list`：列出运行中插件实例快照。
- `instance.get_window`：读取插件 Solo 窗口外观设置。
- `instance.set_window`：更新插件 Solo 窗口外观设置（置顶、穿透、标题栏、透明、显示在任务栏）。
- `instance.center`：把插件窗口居中。
- `instance.devtools`：开关插件窗口开发者工具。

### preset

- `preset.list`：列出分屏预设。
- `preset.get`：读取单个分屏预设。
- `preset.save`：保存分屏预设。
- `preset.delete`：删除分屏预设。
- `preset.run`：按目标模式运行分屏预设。
- `preset.close`：关闭分屏预设。
- `preset.reopen` ★（原 `preset.reopen_slot`）：重新打开分屏预设槽位中的插件。

### theme

- `theme.list`：列出可用主题。
- `theme.get`：读取主题详情与说明书。
- `theme.select`：切换全局或工作区主题。
- `theme.save_schedule` ★（原 `theme.schedule.save`）：保存主题时间表。
- `theme.clone`：克隆主题为私有主题。
- `theme.delete`：删除私有主题。

### interface（★ 原 `ui.*` 的界面包三件套；`ui` 一词留给宿主界面层）

- `interface.list`：列出可用界面包。
- `interface.get`：读取界面包详情。
- `interface.select`：切换当前界面包并重载窗口。

### data

- `data.report`：统计工作区数据占用。
- `data.residuals`：扫描残留数据与残留备份。
- `data.cleanup`：清理插件配置、数据、授权或全部残留。
- `data.clear_site_data`：清除 Weblet 站点数据。

### permission

- `permission.list`：列出工作区全部授权记录。
- `permission.get`：读取单个插件授权记录。
- `permission.entries` ★（原 `permission.list_entries`）：列出授权文件树的目录与文件。
- `permission.save`：保存完整授权记录。

### trash

- `trash.list`：列出回收站条目。
- `trash.delete` ★（原 `trash.soft_delete`）：把工作区文件移入回收站。
- `trash.restore`：从回收站原路恢复条目。
- `trash.purge`：彻底删除回收站条目。
- `trash.empty`：清空回收站。

### backup

- `backup.list`：列出插件或主题备份。
- `backup.restore`：恢复指定备份快照。
- `backup.delete`：删除单份源码备份快照。
- `backup.cleanup`：按保留条数或天数清理备份。

### import

- `import.prepare`：展开暂存源码并扫描候选资源。
- `import.commit`：把候选资源导入工作区。
- `import.from_paths`：从本地路径创建导入暂存会话。
- `import.from_clipboard` ★（原 `import.clipboard`）：读取系统剪贴板内容供源码导入。
- 文件字节上传仍走宿主域 HTTP 端点，不是事件。

### source

- `source.list`：列出挂载源。
- `source.register`：登记本地挂载源。
- `source.scan` ★（原 `source.rescan`）：重新扫描挂载源。
- `source.rename`：重命名挂载源。
- `source.reveal` ★（原 `source.open_dir`）：在系统文件管理器中打开挂载源目录。
- `source.remove`：移除挂载源。

### launcher

- `launcher.list`：列出内置、系统扫描与手动添加的启动器。
- `launcher.scan`：重新扫描系统已安装应用。
- `launcher.add`：手动添加启动器。
- `launcher.update`：更新启动器名称、图标、参数与能力。
- `launcher.delete`：删除手动添加项或隐藏扫描项。
- `launcher.unhide`：取消隐藏扫描项。
- `launcher.launch`：直接启动程序启动器。

### wallpaper

- `wallpaper.list`：列出全局显示器壁纸槽位。
- `wallpaper.update`：保存显示器槽位选中的目标。
- `wallpaper.start`：在指定显示器启动壁纸。
- `wallpaper.stop`：停止指定显示器的壁纸。

### log

- `log.list`：分页查询日志。
- `log.filters`：读取日志筛选选项。
- `log.export`：导出筛选后的日志。
- `log.cleanup`：清理过期日志。
- `log.reveal` ★（原 `log.open_dir`）：打开日志存储目录或导出目录。

### cache

- `cache.list`：扫描全局缓存。
- `cache.clean`：清理指定缓存。

### settings

- `settings.get`：读取全局设置。
- `settings.update`：更新全局设置。

### system

- `system.get_autostart` ★（原 `system.autostart.get`）：读取开机自启状态。
- `system.set_autostart` ★（原 `system.autostart.set`）：设置开机自启。
- `system.get_proxy` ★（原 `system.system_proxy.get`）：读取当前系统手动代理。

### helper

- `helper.docs`：读取 AI 助手内置文档。
- `helper.copy_prompt` ★（原 `helper.copy`）：合并 AI 助手文档与工作区路径并复制到剪贴板。

### dock

- `dock.get`：读取程序坞配置。
- `dock.save`：保存程序坞配置。

## UI 域（surface = ui，仅宿主窗口可调用）

### window

- `window.minimize`：最小化当前宿主窗口。
- `window.toggle_maximize`：切换当前宿主窗口最大化状态。
- `window.close`：关闭当前宿主窗口。
- `window.start_dragging`：开始拖动当前宿主窗口。
- `window.start_resize_dragging`：开始缩放当前宿主窗口。
- `window.set_always_on_top`：设置当前宿主窗口置顶状态。
- `window.get_state`：读取当前宿主窗口状态与平台。
- `window.open_devtools` ★（原 `window.devtools.open`）：打开指定或当前窗口的开发者工具。

### tab（★ 原 `workspace.tabs.*`，工作区主窗标签属于界面状态）

- `tab.list`：读取工作区标签页列表与激活项。
- `tab.activate`：激活指定标签页。
- `tab.close`：关闭指定标签页。
- `tab.reorder`：调整标签页顺序。
- `tab.close_all`：关闭工作区全部标签页。

### dialog

- `dialog.pick_directory`：打开系统目录选择器。
- `dialog.pick_files`：打开系统文件选择器。
- `dialog.alert` ★（原 `dialog.native_alert`）：弹出系统原生提示。
- `dialog.resolve`：统一处理各类弹窗回执。

### view

- `view.open_detail` ★（原 `detail.open`）：打开插件详情、分屏预设编辑或说明书独立窗口。
- `view.open_preview` ★（原 `workspace.files.open_window`）：在独立预览窗口打开工作区文件。
- `view.open_permission` ★（原 `permission.open_dialog`）：打开独立授权弹窗。
- `view.open_control_settings` ★（原 `ui.open_control_settings`）：打开控制中心并定位到工作区设置页面。
- `view.open_workshop` ★（原 `ui.open_workshop`）：打开控制中心并定位到 CogX 工坊首页。
- `view.theme_context` ★（原 `theme.context.update`）：上报控制中心当前域与工作区上下文。

---

# 推送事件（通知）

命名同样为 `<域>.<名词>`，名词用 `changed` 表示资源变化、用明确事件名表示瞬时信号与请求。

| 推送名                                            | 载荷                                            | 投递范围                  |
| ------------------------------------------------- | ----------------------------------------------- | ------------------------- |
| `workspace.changed`                               | `{ workspace_id? }`                             | 控制中心 + 对应工作区窗口 |
| `plugin.changed`                                  | `{ workspace_id }`                              | 控制中心 + 对应工作区窗口 |
| `preset.changed`                                  | `{ workspace_id }`                              | 同上                      |
| `permission.changed`                              | `{ workspace_id, plugin_id }`                   | 同上                      |
| `dock.changed`                                    | `{ workspace_id }`                              | 同上                      |
| `tab.changed`                                     | `{ workspace_id, tabs, active_tab_id }`         | 对应工作区窗口            |
| `theme.changed`                                   | `{ workspace_id, theme }`                       | 控制中心 + 对应工作区窗口 |
| `theme.links_changed`                             | `{ links: string[] }`                           | 按窗口所属主题            |
| `language.changed`                                | `{ language }`                                  | 全部宿主窗口              |
| `developer_mode.changed`                          | `{ enabled }`                                   | 全部宿主窗口              |
| `import.progress`                                 | `{ staging_id, phase, current, total }`         | 发起导入的窗口            |
| `plugin.rate_limited`                             | 同现有载荷                                      | 控制中心                  |
| `view.focus_preset` ★（原 `preset-focus`）        | `{ workspace_id, preset_id }`                   | 对应工作区窗口            |
| `view.settings_requested` ★（原 `settings-open`） | `{ workspace_id, plugin_id, preset_id, panel }` | 控制中心                  |

---

# 权限与边界

- 宿主窗口令牌可调用全部 `business` 与 `ui` 事件；插件令牌调用任一宿主事件均返回 `PERMISSION_DENIED`。
- 未来的 CLI、DeepLink 与 AI 调用方使用独立身份令牌，只允许 `business` 事件；调用 `ui` 事件返回 `NOT_SUPPORTED`。
- `surface` 只写在 Rust 的 `HOST_EVENTS` 表里，生成物同步到 `UI_EVENT_NAMES`；不按窗口类型再区分权限。

---

# 旧方法到新事件的映射

| 旧方法                                                                       | 新事件                                                                                     |
| ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| `workspace.detail`                                                           | `workspace.get`                                                                            |
| `workspace.files.list` / `read` / `search` / `open` / `open_with` / `reveal` | `file.list` / `file.read` / `file.search` / `file.open` / `file.open_with` / `file.reveal` |
| `workspace.files.open_window`                                                | `view.open_preview`                                                                        |
| `workspace.tabs.*`                                                           | `tab.*`                                                                                    |
| `plugin.detail`                                                              | `plugin.get`                                                                               |
| `plugin.open_source_dir`                                                     | `plugin.reveal`                                                                            |
| `plugin.config.get` / `save`                                                 | `plugin.get_config` / `plugin.save_config`                                                 |
| `plugin.instances.list`                                                      | `instance.list`                                                                            |
| `plugin.window.get` / `update` / `center` / `devtools`                       | `instance.get_window` / `set_window` / `center` / `devtools`                               |
| `preset.detail` / `reopen_slot`                                              | `preset.get` / `preset.reopen`                                                             |
| `theme.detail` / `schedule.save`                                             | `theme.get` / `theme.save_schedule`                                                        |
| `theme.context.update`                                                       | `view.theme_context`                                                                       |
| `ui.list` / `detail` / `select`                                              | `interface.list` / `get` / `select`                                                        |
| `ui.open_control_settings` / `open_workshop`                                 | `view.open_control_settings` / `view.open_workshop`                                        |
| `permission.detail` / `list_entries`                                         | `permission.get` / `permission.entries`                                                    |
| `permission.open_dialog`                                                     | `view.open_permission`                                                                     |
| `trash.soft_delete`                                                          | `trash.delete`                                                                             |
| `import.clipboard`                                                           | `import.from_clipboard`                                                                    |
| `source.rescan` / `open_dir`                                                 | `source.scan` / `source.reveal`                                                            |
| `log.open_dir`                                                               | `log.reveal`                                                                               |
| `system.autostart.get` / `set`                                               | `system.get_autostart` / `system.set_autostart`                                            |
| `system.system_proxy.get`                                                    | `system.get_proxy`                                                                         |
| `helper.copy`                                                                | `helper.copy_prompt`                                                                       |
| `detail.open`                                                                | `view.open_detail`                                                                         |
| `dialog.native_alert`                                                        | `dialog.alert`                                                                             |
| `window.devtools.open`                                                       | `window.open_devtools`                                                                     |
| 其余同名方法                                                                 | 原名为 `域.动作` 的保持不变（如 `workspace.create`、`plugin.run`）                         |

---

# 名词与概念

- **事件**：一次带名字的调用或一次带名字的推送；请求事件写成 `<域>.<动作>`。
- **surface**：事件的调用面标记，`business` 为产品能力，`ui` 为宿主窗口专属动作。
- **HostRequest**：Rust 侧带标签的事件请求枚举，事件名的唯一写法。
- **HostEventMap**：由事件表生成的 TS 映射，约束 `emit` 的事件名、入参与返回值。
- **命名空间薄封装**：生成在 `client.emit` 之上的 `client.api.<域>.<动作>` 函数，供 UI 代码以函数调用方式使用。
