# ui-api.md

**受众**：CogX 宿主前端维护者，以及后续重写 UI 层的人。

**范围**：ui-api 的设计原则、传输约定、宿主 UI 权限、事件表（`business` / `ui` 两级 surface）、文件传输、推送事件与前端组合职责；事件契约以 `crates/core/src/contract/host_api/events.rs` 与 `src-tauri/src/host/` 为准，类型由 typegen 生成到 `frontend/shared/types`。事件化设计约定见仓库 `doc/ui-api事件设计.md`，逐事件说明以本文为准。

**目的**：把宿主前端与 Rust 的调用方式收口成一套事件接口——一次调用就是一个 `<域>.<动作>` 事件。Rust 负责数据规范约束、持久化、服务端调度、通信、事件、重计算以及列表的搜索、筛选、排序与分页；状态合并、兼容判断、说明书清洗渲染等展示组合放在前端。TS 客户端 `frontend/ui-api` 的唯一公共入口是 `@cogx/ui-api` 根路径，按资源组织为命名空间对象；TS 命名空间两段结构与事件名一一对应（统一 snake_case，如 `api.instance.set_window()` 对应 `instance.set_window`），每个调用只接收一个对象参数（无参数则省略），字段与 Rust 生成的 `*Params` 完全同名，返回值与 Rust 响应对象完全一致且不再解包。整个前端只有两块接口：`plugin-api` 给插件开发者，`ui-api` 给 CogX 自己的 UI 层；UI 层不调用 `plugin-api`，插件也不能调用 `ui-api`。

## 设计原则

- **Rust 掌控规则与落盘**：默认值、常量、命名清洗、路径安全、权限判定、文件落盘、原生窗口与调度都在 Rust；前端不复制常量与默认值，统一从 `settings.get`、`trash.list` 等接口读取。
- **事件化命名**：事件名固定 `<域>.<动作>` 两段，动词取固定词表——集合用 `list`，单条读取用 `get`，配置与状态更新用 `update`，整份资源保存用 `save`，选中切换用 `select`，创建用 `create`，删除用 `delete`，其余业务动作保留明确动词（`run` / `close` / `scan` / `reveal` 等）。
- **列表与单条分开**：`list` 与 `get` 各自独立，列表可能很大时页面可以只按已知标识调用 `get`，不需要先拉整张列表；`workspace.get`、`preset.get` 与列表返回同一种资源结构，但仍是独立方法。
- **列表只返回资源本体与分页元数据**：`list` 不夹带展示文案与无关派生字段，但返回 `page`、`page_size`、`total`、`has_more`；搜索、筛选、排序与分页全部由 Rust 端完成，前端只传查询参数并按页追加展示。
- **统一分页**：所有集合 `list` 都支持 `page` / `page_size` 以及各自文档声明的 `search` / 筛选 / `sort` / `order` 参数；默认每页条数由前端决定（当前为 30），`page_size` 上限 200，缺省由 Rust 回退为 30。
- **重计算留在 Rust**：磁盘占用扫描、内存采样、日志读写、缓存会话扫描、导入解压、主题与 UI 扫描、运行实例快照、跨窗口主题清空与窗口重载由 Rust 执行；前端按需调用，不在页面里重复扫描。
- **前端组合优先**：插件有效开关、授权标记、工作区插件数量与标题、主题兼容性、内置与可删除判断、时间表编辑、说明书渲染与清洗、图标兜底色与统计合计都由前端从原始资源组合；列表搜索、筛选、排序与分页不在此列，统一走 Rust。
- **写入仍由 Rust 校验**：所有 `update`、`save`、`select`、`create`、`delete` 与动作事件都在 Rust 侧做参数、权限、存在性与兼容性校验；前端组合出的结果不能绕过 Rust 约束。
- **响应直接给资源**：所有列表响应统一使用 `items` 字段承载当前页数组（如 `{ items, page, page_size, total, has_more }`），其余域内元数据仍作为同级字段返回；单条资源响应直接返回资源本体（如 `WorkspaceView`、`PresetView`，不再包一层 `{ workspace }` 之类的键），动作响应使用 `{ ok: true }` 或最小结果字段；错误统一为 `{ code, message }`。
- **存储全部落盘**：宿主前端不使用 `localStorage`、`sessionStorage`、IndexedDB 或 Cookie 保存业务状态；需要持久化的设置、时间表与界面偏好统一写回 Rust 管理的文件。

## 列表查询约定

- 所有集合 `list` 入参都接受可选字段：`page`（从 1 开始，缺省 1）、`page_size`（缺省 30，最大 200）、`search`（搜索关键字）、`sort`（各自声明的排序键）与 `order`（`"asc"` / `"desc"`）；具体方法另有来源、启用状态等工作区相关筛选字段。
- 所有集合列表响应都在 `items` 之外附带 `page`、`page_size`、`total` 与 `has_more`；后端返回已切片后的当前页数组。
- 前端决定每页条数：普通管理页使用 `DEFAULT_PAGE_SIZE = 30`（`frontend/ui-origin/src/ui/pagination.ts`），需要一次性拿到完整切片供切换器、插件坞等共享使用的内部拉取使用 `ALL_ITEMS_PAGE_SIZE = 200`。
- 搜索、筛选、排序与分页逻辑全部在 Rust 端，前端不再对列表结果做二次过滤或排序。

## 入口与传输

- 宿主页面通过 `createHostClient()` 读取 `#cogx-bootstrap`、启动 WS 传输并返回 `HostClient`：`{ api, emit(event, data?), on(event, handler), onOpen(handler), onPush(event, handler), dispose() }`。`bootstrap` 与 `transport` 均不对外暴露；业务代码只调用 `client.api.<域>.<动作>`、`client.onOpen` 与 `client.on`（`onPush` 为等价别名），不直接操作 `WebSocket` 或裸写 `invoke` / `listen`；`@cogx/ui-api/api/*`、`host*`、`transport` 等内部路径不对 UI 层开放。命名空间对象由 `routes.ts` 推导的路由树递归装配：路由树在模块加载时由生成的 `HOST_EVENT_NAMES` 按 `<域>.<动作>` 拆分得到，不维护手写路由表；每个方法直接对应 `HostEventMap` 中的 wire 方法，无手写包装层；`api.import` 命名空间额外提供 `upload_file` / `upload_directory` 两个 HTTP 上传方法。
- 前端状态约定：每个窗口由一个数据仓库统一拉取宿主数据并订阅推送刷新（控制中心 `control/store.ts`，工作区主窗、独立插件坞与独立预设窗共用 `data/workspace-store.ts`；工作区标签页另由 `pages/workspace/workspace-tabs.ts` 订阅 `tab.changed` 推送维护），页面只读取仓库里的响应式状态；写操作仍由具体页面调用 `client.api.*` 完成，写完只刷新对应 ui-api 区域的分片（`plugins` / `presets` / `dock` / `themes` / `settings` 等），不做全量拉取；每个分片自带请求合并与补拉，短时间内多次触发只发一轮请求。推送由数据仓库、语言模块、开发者工具栏与页面各自通过 `client.onPush(event, handler)` 按事件名订阅（返回取消订阅函数），不再设共享事件中心。
- 宿主界面不再读取 WebView 的 `navigator.language`：控制中心与所有宿主窗口统一通过 `settings.get` 读取 `settings.language`，切换语言调用 `settings.update({ language })`；启动时 Rust 已把默认设置写入 `settings.json`，`settings.get` 返回的字段总是完整、具体，前端不再维护默认值副本。
- 所有 `api.*` 方法名、入参字段与返回值字段与 Rust `host_api` 契约一一对应且统一 snake_case：入参为单个对象（可选项可省略，显式 `null` 表示清空），返回值直接是本文列出的响应对象；前端按需组合原始资源，不做二次转换。
- 所有宿主窗口共用 WS 端点 `ws://cogx.localhost:<端口>/__plugin_api/ws`，只收发二进制帧：`[版本 u8][类型 u8][头长度 u32 大端][UTF-8 JSON 头][可选原始载荷]`；文本帧直接忽略并记警告。
- 请求头：`{ id, token, event, data }`。
- 响应头：`{ id, ok: true, data }` 或 `{ id, ok: false, error: { code, message } }`。
- 推送头：`{ event, sender, data, binary }`；宿主推送的 `sender` 固定为 `"CogX"`；`binary` 为 `true` 时 `data` 为 `null`，原始载荷在帧载荷区。
- 所有通信字段统一 snake_case；错误结构统一为 `{ code, message }`。TS 侧统一抛出 `HostApiError`（`Error` 子类，带 `code`）；展示文案用 `errorMessage(error)` 获取，已知错误码由宿主前端注册的翻译器查字典，未知错误回退后端诊断文本；需要优先展示后端诊断细节（如网络地址、HTTP 状态与清单校验错误）时用 `errorDetail(error)`，它在 `message` 非空时直接返回诊断文本，否则回退 `errorMessage(error)`。
- 本地文件读取走插件域无状态 HTTP 静态资源服务，不走宿主 API；插件导入的文件字节走宿主域上传端点，见「文件传输」。
- 同一连接上的请求并发执行，慢调用不阻塞其它请求；写入同一文件的请求由文件层串行化。
- 推送事件名、插件保留事件名与出网限额常量由 Rust 契约生成到 `frontend/shared/types/events.ts` 与 `frontend/shared/types/limits.ts`，`ui-api` 直接引用，不手写副本。

## 宿主 UI 权限

宿主 UI 层全部属于宿主域：控制中心、工作区主窗、Dock、分屏预设窗、独立文件预览窗、独立详情窗与各类弹窗都使用同一套 `ui-api`，权限完全等效，可调用 `HOST_EVENTS` 里的全部事件，不按窗口类型再做区分。

- 事件总表 `HOST_EVENTS` 是唯一清单，Rust 的 `HostRequest` 枚举对每个事件做穷尽分发；未登记事件返回 `NOT_SUPPORTED`，字段不合法返回 `INVALID_ARGUMENT`，插件令牌调用宿主事件返回 `PERMISSION_DENIED`。
- 调用面按“是否改变工作区运行状态”划分：只影响宿主窗口外观、弹窗、导航与标签栏视图的事件（`window.*`、`view.open_*`、`dialog.*`、`tab.list` / `tab.activate` / `tab.reorder`、`file.open` 等）归 `ui`；会结束插件或预设实例、改变持久或运行状态的事件（`workspace.*`、`plugin.*`、`preset.*`、`tab.close`、`tab.close_all` 等）归 `business`，供后续 CLI / DeepLink / AI 直接调用。
- `workspace_id` 等参数由方法自身校验工作区是否存在，不再按调用窗口限制可访问的工作区。
- 弹窗回调统一走 `dialog.resolve`，按 `kind` 区分：`notify`（通知点击/关闭）、`confirm`（确认窗）、`fault`（故障窗）、`auth_dismiss`（关闭调用方独立授权弹窗）、`auth_open_center`（关闭授权弹窗并定位控制中心权限与配额面板）。
- `window.open_devtools` 的 `window_label` 可选；省略或为空时打开调用方当前窗口，传入标签可打开任意宿主窗口或插件窗口的开发工具。

## 资源与方法

TS 命名空间对象与 wire 事件一一对应，事件名不做驼峰改写：`api.workspace.list()` 对应 `workspace.list`，`api.workspace.open_dir({ workspace_id })` 对应 `workspace.open_dir`，`api.instance.set_window()` 对应 `instance.set_window`。每个方法的参数对象与 `crates/core/src/contract/host_api/params/` 里的 `*Params` 同源，返回值与 `host_api/results/`（`mod.rs` 与 `lists.rs`）或已有视图类型同源；typegen 会把两者一起导出到 `frontend/shared/types`。无参方法直接省略入参；入参字段全部可选时对象可省略；含必填字段时必须传入对象。

### workspace

- `workspace.list({ search?, sort?, order?, page?, page_size? })`
  - 入参：可选的 `search`、`sort`（`default` 登记顺序 / `name` / `id` / `last_opened`）、`order`、`page`、`page_size`。
  - 返回：`{ items: WorkspaceView[], page, page_size, total, has_more }`。
  - 行为：返回已登记工作区及打开状态；“已打开”表示工作区主窗已打开，若运行时仅因 Solo 窗口按需加载而主窗尚未打开仍视为未打开；搜索、排序与分页由 Rust 完成，`sort=default` 沿用登记顺序（`workspace.reorder` 持久化的顺序）。
- `workspace.get({ workspace_id })`
  - 入参：`workspace_id` 必填。
  - 返回：`WorkspaceView`。
  - 行为：读取单个工作区登记记录、打开状态与偏好；不存在返回 `NOT_FOUND`。独立于列表用于大列表场景按标识取单条。
- `workspace.check_path({ path })`
  - 入参：`path` 为待检查的目录路径，支持用户手动粘贴。
  - 返回：`{ valid: boolean, reason: string | null }`；`reason` 取 `empty` / `not_found` / `not_directory` / `duplicate` / `dot_directory`。
  - 行为：只校验不落盘；目录必须存在、是真实目录、不在点开头目录内且未被登记。
- `workspace.create({ path, name? })`
  - 入参：`path` 为已选目录绝对路径；`name` 省略时由 Rust 取目录名。
  - 返回：`WorkspaceView`。
  - 行为：校验目录可用性并初始化 `.cogx/`，登记到全局索引；路径不可用等错误返回 `NOT_FOUND` / `INVALID_ARGUMENT`，失败不落盘。
- `workspace.update({ workspace_id, name?, clear_auth_on_update?, open_with?, keep_tabs_on_close?, auto_start?, file_open? })`
  - 入参：除 `workspace_id` 外至少传一个可选字段；`open_with` 为多选启动器标识列表（来自 `launcher.list`，至少一项，不再限制固定五种程序）；`keep_tabs_on_close` 控制关闭工作区主窗时是否保留标签栏快照，默认 `true`；`auto_start` 为随工作区主窗启动的 `StartupTarget[]`（`kind` 取 `plugin` / `preset`）；`file_open` 为打开方式配置 `FileOpenPreferences`（`default_launchers` 通用打开方式 + `directory_launchers` 目录打开方式 + `rules` 后缀规则；固定预览后缀为 HTML 原生支持的图片、音视频与文本/代码格式，后端规范化后强制存在并带 `fixed: true`、`preview: true`，其余后缀可配置预览开关与打开方式启动器列表）。
  - 返回：`WorkspaceView`。
  - 行为：只更新传入字段，未传字段保持不变；`open_with` 去空白去重后落盘，`file_open` 由 Rust 规范化后缀与通用打开方式并补齐全部固定预览规则；关闭工作区主窗或调用 `workspace.close` 时只结束主窗内嵌的 Dock 标签实例，Solo、独立分屏预设与独立 Dock 窗口继续运行；主窗关闭时按 `keep_tabs_on_close` 保存或清空 `workspace.json` 中的标签快照；再次 `workspace.open` 时若开启保留标签则按原顺序恢复标签并唤醒对应插件与预设，随后执行 `auto_start` 列表（重复启动由调度器按令牌表合并）；返回最新资源并推送 `workspace.changed`；没有可更新字段返回 `INVALID_ARGUMENT`。
- `workspace.delete({ workspace_id })`
  - 入参：`workspace_id` 必填。
  - 返回：`{ ok: true }`。
  - 行为：注销索引并回收工作区短 ID，磁盘目录保留；工作区已加载运行时先执行完整关闭（结束实例并关闭 Solo、独立分屏预设、独立 Dock、文件预览与详情窗口，回收对应令牌）；推送 `workspace.changed`。
- `workspace.open({ workspace_id })` / `workspace.close({ workspace_id, stop_plugins? })`
  - 入参：`workspace_id` 必填；`stop_plugins` 可选，默认 `false`。
  - 返回：`WorkspaceView`。
  - 行为：`open` 确保工作区主窗打开并恢复运行环境：未加载运行时先加载并扫描，运行时已由 Solo 窗口或独立 Dock 窗口按需加载但主窗尚未打开时补齐程序坞能力、请求打开主窗并按 `keep_tabs_on_close` 恢复标签；已经打开时聚焦现有主窗；`close` 只关闭工作区主窗并结束主窗内的 Dock 标签实例，不关闭 Solo、独立分屏预设与独立插件坞等独立窗口，无存活窗口与运行实例时自动卸载运行时；`stop_plugins` 为 `true` 时联动关闭所有插件：关闭分屏预设承载窗口、终止工作区内全部插件实例并清理壁纸槽位；均校验工作区存在，失败返回 `NOT_FOUND`。
- `workspace.move({ workspace_id, path })` / `workspace.relocate({ workspace_id, path })`
  - 入参：`workspace_id` 必填，`path` 为目标目录绝对路径。
  - 返回：`WorkspaceView`。
  - 行为：`move` 移动工作区目录并更新索引；`relocate` 用于失效工作区重新定位到已有目录；目标非法或冲突返回 `INVALID_ARGUMENT` / `NOT_FOUND`。
- `workspace.reorder({ workspace_ids })`
  - 入参：`workspace_ids` 为全部工作区短 ID 的新顺序。
  - 返回：`{ items: WorkspaceView[] }`。
  - 行为：必须恰好覆盖当前全部工作区，缺失、重复或未知标识返回 `INVALID_ARGUMENT`；顺序决定后续启动顺序与列表展示顺序。
- `workspace.open_dir({ workspace_id })`
  - 入参：`workspace_id` 必填。
  - 返回：`{ ok: true }`。
  - 行为：用工作区设置里的全部“打开工作区”启动器（`preferences.open_with`，可同时多个，标识来自 `launcher.list`）打开工作区目录；目录不可用返回 `NOT_FOUND`，任一启动器缺失或启动失败返回带标识的错误。
- `tab.reorder({ workspace_id, tab_ids })`
  - 入参：`workspace_id` 与新的标签页标识顺序。
  - 返回：`{ items: WorkspaceTabView[], active_tab_id: string | null }`。
  - 行为：仅调整内存中的标签顺序并推送 `tab.changed`，不落盘。
- `tab.close_all({ workspace_id })`
  - 入参：`workspace_id` 必填。
  - 返回：空标签列表与 `active_tab_id: null`。
  - 行为：关闭全部标签（含文件预览）；插件标签结束对应实例并推送 `plugin.changed`，预设标签关闭对应预设，随后推送 `tab.changed`。
- `file.list({ workspace_id, path })`
  - 入参：`workspace_id` 与 `path` 必填；`path` 为相对工作区根的目录路径，空字符串表示根目录。
  - 返回：`{ items: WorkspaceFileEntry[], truncated: boolean }`；条目含 `path`、`name`、`is_directory`、`size`、`modified`。
  - 行为：列出单层目录供文件列表使用；不隐藏 `.` 开头的目录与文件，跳过符号链接，目录在前、文件在后按名称升序，超过 5000 条截断；拒绝绝对路径、`..` 越界与非法路径，工作区不存在返回 `NOT_FOUND`。
- `file.create({ workspace_id, path })`
  - 入参：`workspace_id` 与 `path` 必填；`path` 为相对工作区根的新文件路径（含文件名的后缀），父目录必须已存在。
  - 返回：新建文件的 `WorkspaceFileEntry`（`path`、`name`、`is_directory: false`、`size: 0`、`modified`）。
  - 行为：按资源管理器路径规则校验（允许 `.` 开头的真实文件名，拒绝空段、`.`、`..`、非法字符、保留名与末尾空格/点），父目录不存在返回 `NOT_FOUND`、父路径不是目录或目标已存在返回 `INVALID_ARGUMENT`；以独占创建方式写入空文件（不覆盖已有文件），成功后写 `workspace.files` 系统日志（`CREATED`，记录相对路径）。
- `file.read({ workspace_id, path })`
  - 入参：`workspace_id` 与 `path` 必填；`path` 为相对工作区根的文件路径。
  - 返回：`{ kind: "text" | "image" | "html" | "audio" | "video" | "unsupported", content, size, openers }`；`openers` 为该后缀实际生效的启动器标识列表（通用打开方式在前，后缀规则在后，去重保序，并按启动器能力过滤：只保留声明支持该后缀或 `*` 的程序）。
  - 行为：只读预览；文本按 UTF-8 返回原文，图片与音视频转 data URL，HTML 返回原文由前端沙箱 iframe（`sandbox=""`，禁用脚本）渲染，二进制或超过上限（文本/图片 2 MB，音视频 16 MB）的文件返回 `unsupported` 占位；规则中关闭预览的非固定后缀也返回 `unsupported` 并携带 `openers`；目录、越界路径与不存在返回对应错误。
- `file.search({ workspace_id, query, limit? })`
  - 入参：`workspace_id` 与 `query` 必填；`query` 为搜索关键字（忽略大小写，空串返回空结果）；`limit` 可选，默认 50、范围 1–200。
  - 返回：`{ items: WorkspaceFileSearchHit[], truncated: boolean }`；命中含 `path`、`name`、`kind`（`name` / `content`）、`line` 与 `snippet`。
  - 行为：递归搜索工作区文件名与文本内容，跳过符号链接、`.cogx` 与 `.git` 目录；文件名命中排在内容命中之前，再按路径与行号排序；单次最多扫描 4000 个文件、深度 12 层，超过 2 MB 或非 UTF-8 的文件只匹配文件名。
- `file.open({ workspace_id, path })`
  - 入参：`workspace_id` 与 `path` 必填；`path` 为相对工作区根的文件路径。
  - 返回：`{ items: WorkspaceTabView[], active_tab_id: string | null }`。
  - 行为：由 Rust 校验文件存在并解析渲染处理器（当前内置只读预览为 `renderer = "builtin.preview"`、`editable = false`），打开或激活 `file:<path>` 标签页并推送 `tab.changed`；目录、越界路径与不存在返回对应错误。未来点击文件可由 Rust 改派给插件处理器，前端只按标签的 `renderer` 渲染。
- `file.open_with({ workspace_id, path, launcher_id? })`
  - 入参：`workspace_id` 与 `path` 必填（文件或目录均可）；`launcher_id` 可选，省略表示用系统默认程序打开。
  - 返回：`{ ok: true }`。
  - 行为：校验路径存在后按启动器配置打开（内置 `explorer` 对文件在系统文件管理器中选中该文件、对目录打开该目录，内置 `terminal` 定位到文件所在目录或目标目录），或调用系统默认程序打开；启动器不存在返回 `NOT_FOUND`。
- `file.reveal({ workspace_id, path })`
  - 入参：`workspace_id` 与 `path` 必填（文件或目录均可）。
  - 返回：`{ ok: true }`。
  - 行为：校验路径存在后在系统文件管理器中显示并选中该路径（Windows `explorer /select`、macOS `open -R`、其它平台打开所在目录）；无窗口层的测试环境静默成功。
- `view.open_preview({ workspace_id, path })`
  - 入参：`workspace_id` 与 `path` 必填。
  - 返回：`{ ok: true }`。
  - 行为：校验文件存在后向窗口层发送 `OpenFilePreview` 请求，按工作区与相对路径打开单例 `file.html` 独立预览窗口并聚焦已有窗口。
- `tab.list({ workspace_id })`
  - 入参：`workspace_id` 必填。
  - 返回：`{ items: WorkspaceTabView[], active_tab_id: string | null }`；标签字段含 `tab_id`、`kind`（`file` / `plugin` / `preset`）、`title`、`path`、`plugin_id`、`preset_id`、`renderer`、`editable`。
  - 行为：读取 Rust 内存里的工作区标签页；首次读取时把运行中的嵌入式预设与 Dock 插件补成初始标签（预设在前、插件在后）；标签顺序可调整但仅保存在内存中，关闭工作区主窗时按 `keep_tabs_on_close` 写入或清空 `workspace.json` 的 `tabs` 快照。
- `tab.activate({ workspace_id, tab_id })`
  - 入参：`workspace_id`、`tab_id` 必填。
  - 返回：`{ items: WorkspaceTabView[], active_tab_id: string | null }`。
  - 行为：激活指定标签并推送 `tab.changed`；标签不存在时保持当前激活项。
- `tab.close({ workspace_id, tab_id })`
  - 入参：`workspace_id`、`tab_id` 必填。
  - 返回：`{ items: WorkspaceTabView[], active_tab_id: string | null }`。
  - 行为：移除标签并推送 `tab.changed`；关闭激活标签时优先激活右侧相邻标签，其次左侧；关闭插件标签会结束对应运行实例并推送 `plugin.changed`，关闭预设标签会关闭对应预设并推送 `preset.changed`，文件标签只移除标签。

### data

- `data.report({ workspace_id, plugin_id?, record_usage? })`
  - 入参：`workspace_id` 必填；`plugin_id` 可选，只统计指定插件（插件详情等单条场景使用，避免扫描整个工作区）；`record_usage` 默认 `false`，只有显式传 `true` 才写入 usage 快照日志。
  - 返回：`WorkspaceDataView`，含 `workspace_id`、`collected_at`、`cogx_memory_bytes`、`plugins: PluginUsageView[]`。
  - 行为：重计算接口，异步扫描各插件代码与数据占用、汇总启动阶段与内存采样；`plugins` 由 Rust 按数据占用、代码占用从大到小排序，最后按插件标识升序；合计由前端累加；普通读取不落盘。
- `data.residuals({ workspace_id, search?, sort?, order?, page?, page_size? })`
  - 入参：`workspace_id` 必填；其余可选字段控制搜索、排序与分页。
  - 返回：`{ items: ResidualEntryView[], theme_backups: ThemeBackupResidualView[], collected_at, page, page_size, total, has_more }`；不返回聚合字段。
  - 行为：扫描未添加到工作区的插件存储、授权、配置、备份与已删除主题的备份目录；`items` 支持 `search`、`sort`（`default` 插件标识升序 / `size`）、`order`、`page`、`page_size`，搜索、排序与分页由 Rust 完成；总容量由前端累加 `items[].size_bytes` 与 `theme_backups[].size_bytes`。
- `data.cleanup({ workspace_id, plugin_id?, target })`
  - 入参：`target` 取 `config` / `storage` / `auth` / `all`；前三个必须带 `plugin_id`，`all` 忽略 `plugin_id`。
  - 返回：`{ freed_bytes, plugin_count, theme_backup_count }`。
  - 行为：`config` 重置配置并推送默认配置；`storage` 终止实例并删除插件数据空间；`auth` 清除授权记录并把配额归默认；`all` 清理全部残留与残留主题备份，并清理 Weblet 站点数据；返回实际释放字节与影响数量。
- `data.clear_site_data({ workspace_id, plugin_id })`
  - 入参：`workspace_id`、`plugin_id` 必填。
  - 返回：`{ cleared: boolean }`。
  - 行为：只支持 Weblet；非 Weblet 返回 `NOT_SUPPORTED`；先结束该插件运行实例，再删除其按工作区隔离的站点数据 profile；删除失败重试三次后报 `INTERNAL`。

### plugin

- `plugin.list({ workspace_id, search?, source?, enabled?, category?, sort?, order?, page?, page_size? })`
  - 入参：`workspace_id` 必填；其余可选字段控制搜索、来源筛选、有效启用状态筛选、分类筛选（`private` 工作区私有 / `added` 已添加到工作区 / `missing` 已添加但无代码 / `not_added` 未添加）、排序与分页。
  - 返回：`{ items: PluginView[], sources: string[], category_counts: PluginCategoryCounts, page, page_size, total, has_more }`。
  - 行为：先重扫工作区代码并把旧版误标为未添加的挂载源记录恢复为已添加，再合并 `plugins.json` 登记项；同时把已登记 GitHub 源清单里的插件条目合成为 `installed: false`、`record: null` 的 `PluginView`（归入 `not_added` 未添加分类，供安装并添加）；旧版登记快照缺少条目明细时先尝试拉取远程清单补齐。`added=true` 但代码不在本机的插件归入 `missing`（已添加但无代码），保留记录与偏好（数据与授权不动），代码或挂载源恢复后自动回到 `added`。搜索、筛选、排序与分页在 Rust 端完成，`category_counts` 为搜索/来源/启用筛选后、分类筛选前的四类数量；不返回有效开关、运行状态、授权标记或磁盘占用，前端按需关联其它接口。
- `plugin.get({ workspace_id, plugin_id })`
  - 入参：`workspace_id`、`plugin_id` 必填。
  - 返回：`{ plugin: PluginView, readme: PluginReadme | null }`。
  - 行为：重扫后返回单个插件原始资源与说明书原文（Markdown 或 HTML），清洗渲染由前端完成；既未安装也未添加到工作区时返回 `NOT_FOUND`。
- `plugin.update({ workspace_id, plugin_id, added?, enabled?, auto_reload?, navbar?, default_mode?, clear_default_mode? })`
  - 入参：`workspace_id`、`plugin_id` 必填，其余为可选补丁；`added` 表示添加到工作区（历史字段 `favorited` 读入时自动迁移为 `added`）；`clear_default_mode: true` 清空默认形态覆盖；`default_mode` 接受 `dock` 或 `solo`，`wallpaper` 只是临时运行模式不能设为默认，Weblet 不允许设为 `dock`。
  - 返回：`PluginView`。
  - 行为：只修改传入字段并落盘 `plugins.json`，返回最新资源并推送 `plugin.changed`；未传任何字段时返回当前资源；取消工作区添加只清理登记记录，不依赖本机是否存在插件代码，代码缺失的插件清理后返回 `installed: false`、`record: null` 的资源；禁用或取消添加会结束运行实例并清理壁纸槽位；其余情况下插件不存在返回 `NOT_FOUND`。
- `plugin.get_config({ workspace_id, plugin_id })`
  - 入参：`workspace_id`、`plugin_id` 必填。
  - 返回：`PluginConfig`。
  - 行为：按插件 `meta.config` 的 JSON Schema 子集解析当前生效配置；未声明键丢弃，非法或缺失值按“合法存储值 → `default` → `null`”由 Rust 降级。
- `plugin.save_config({ workspace_id, plugin_id, config })`
  - 入参：`config` 为完整配置对象。
  - 返回：`PluginConfig`。
  - 行为：Rust 按 schema 校验并归一化后落盘；推送 `config-change` 给宿主、推送 `_cogx_config` 与 `config-change` 给运行中插件；返回归一化后的生效配置。
- `plugin.run({ workspace_id, plugin_id, mode? })`
  - 入参：`workspace_id`、`plugin_id` 必填；`mode` 可选，取 `dock` / `solo` / `wallpaper`，缺省沿用当前形态或插件默认形态（Weblet 固定 `solo`）。
  - 返回：`PluginView`。
  - 行为：要求插件已添加到工作区且已启用（内置默认启用），否则返回对应错误；`dock` / `solo` 未运行时按目标形态启动，已运行且形态相同则聚焦现有实例，形态不同则保留令牌原子切换；`wallpaper` 走全局壁纸槽位轮转（按上次槽位序号寻找未运行显示器，占满后从显示器 1 覆盖），不要求插件已启动或工作区主窗已打开；Dock 形态会打开或聚焦工作区主窗，Solo / Weblet 与壁纸形态不唤醒主窗；Weblet 传 `dock` 或 `wallpaper` 返回 `INVALID_ARGUMENT`；启动或切换失败按宿主规则弹故障提示并返回错误。
- `plugin.close({ workspace_id, plugin_id })`
  - 入参：`workspace_id`、`plugin_id` 必填。
  - 返回：`{ ok: true }`。
  - 行为：结束运行实例但保留登记与启用状态，推送 `plugin.changed`；关闭 Solo / Weblet 前先把窗口最新状态落盘，再吊销令牌并请求关闭窗口。
- `plugin.restart({ workspace_id, plugin_id, mode? })`
  - 入参：`workspace_id`、`plugin_id` 必填；`mode` 可选，取 `dock` / `solo` / `wallpaper`，缺省沿用当前形态。
  - 返回：`PluginView`。
  - 行为：彻底重启插件：保留令牌，先关闭旧展示面，再从磁盘重新读取授权、配额与配置写入令牌表并按目标形态重新展示；同形态原地重启，异形态原子切换；未运行时按目标或默认形态启动；`wallpaper` 走全局壁纸槽位轮转。
- `plugin.delete({ workspace_id, plugin_id })`
  - 入参：`workspace_id`、`plugin_id` 必填。
  - 返回：`{ removed: boolean }`。
  - 行为：只允许删除私有本地插件代码；删除前自动备份代码快照，随后移除代码目录与登记项，插件数据保留；内置/挂载来源返回 `NOT_SUPPORTED` 等错误。
- `plugin.clone({ workspace_id, plugin_id, copy_data? })`
  - 入参：`copy_data` 默认 `false`，为 `true` 时连同存储数据复制。
  - 返回：`PluginView`。
  - 行为：克隆为新的 `local` 私有插件并分配不冲突的插件名；内置来源拒绝克隆。
- `plugin.reveal({ workspace_id, plugin_id })`
  - 入参：`workspace_id`、`plugin_id` 必填。
  - 返回：`{ ok: true }`。
  - 行为：在系统文件管理器中打开该私有插件的代码目录；非私有或不存在返回 `NOT_FOUND` / `NOT_SUPPORTED`。
- `instance.list({ workspace_id, search?, sort?, order?, page?, page_size? })`
  - 入参：`workspace_id` 必填；其余可选字段控制搜索（插件标识、名称与运行形态）、排序（`default` / `name` / `id` / `started`）与分页；工作区运行时未加载时返回空列表，仅打开 Solo 窗口时运行时已按需加载，仍会列出运行实例。
  - 返回：`{ items: RunningPluginView[], page, page_size, total, has_more }`。
  - 行为：返回当前运行实例快照（当前页）（运行形态、生命周期状态、启动时间、启动代次 `launch_id`、承载预设、Solo/Weblet 窗口状态、`transparent_allowed`、开发者工具开关、内存估算，以及 `token_ready` / `api_ready` / `page_ready` 三项就绪状态；前端以 `launch_id` 变化判断承载 iframe 需要重建）；一般 Solo 插件的 `transparent_allowed` 为 `true`，Weblet 的 `transparent_allowed` 为 `false`；Weblet 的 `solo_window.titlebar` 恒为 `true`；插件标题、Weblet 标记与授权从 `plugin.list` / `permission.list` 由前端关联。
- `instance.get_window({ workspace_id, plugin_id })`
  - 入参：`workspace_id`、`plugin_id` 必填。
  - 返回：`{ state: SoloWindowState, instance: RunningPluginView | null }`；`state` 为 Solo 窗口外观与几何状态，`instance` 仅在插件以 Solo/Weblet 运行时返回最新实例快照，未运行或非 Solo 形态为 `null`。
  - 行为：未保存时按 `meta.solo` 兜底并应用 Weblet 约束：一般 Solo 插件可开启透明背景；Weblet 强制不透明（`transparent` 恒为 `false`）、强制保留系统标题栏（`titlebar` 恒为 `true`）且不支持鼠标穿透（`click_through` 恒为 `false`）；`show_in_taskbar` 默认 `false`，Solo 与 Weblet 均可在任务栏显示开关中按需开启。
- `instance.set_window({ workspace_id, plugin_id, always_on_top?, click_through?, titlebar?, transparent?, show_in_taskbar? })`
  - 入参：`workspace_id`、`plugin_id` 必填；只更新传入字段，省略或 `null` 表示不修改；`titlebar` 控制是否显示系统原生标题栏与边框；`transparent` 控制 Webview 背景是否透明；`show_in_taskbar` 控制是否在系统任务栏显示窗口。
  - 返回：`{ state: SoloWindowState, instance: RunningPluginView | null }`。
  - 行为：运行与否均可调用，写盘 `.cogx/state/<plugin_id>.json`；运行中的 Solo/Weblet 实例会实时应用并返回最新实例快照（含 `set_skip_taskbar`），Dock 运行中或未运行时只写盘、`instance` 为 `null`；不广播 `plugin.changed`，调用方用返回值本地更新，避免高频勾选触发全窗口刷新；Weblet 策略约束同 `instance.get_window`。
- `instance.center({ workspace_id, plugin_id })`
  - 入参：`workspace_id`、`plugin_id` 必填。
  - 返回：`RunningPluginView`。
  - 行为：只适用于 Solo 且需要窗口层；把窗口移回主显示器中央并持久化位置，推送 `plugin.changed`。
- `instance.devtools({ workspace_id, plugin_id, open })`
  - 入参：`workspace_id`、`plugin_id`、`open` 必填。
  - 返回：`RunningPluginView`。
  - 行为：只适用于 Solo 形态；打开或关闭承载窗口的开发者工具并直接返回最新实例，不再广播 `plugin.changed`。

### import

- `import.prepare({ staging_id })`
  - 入参：`staging_id` 为 32 位小写十六进制暂存会话编号。
  - 返回：`{ staging_id, source_name, candidates: ImportCandidateView[] }`；候选字段为 `kind`（`plugin` / `theme`）、`original_name`、Rust 预清洗的 `resource_name` 与可空 `title`（单 HTML 为页面标题，主题为 `meta.json.title`，目录/zip 插件为 `null`）。
  - 行为：zip 会话解压到 `content/` 并扫描候选，目录会话标记就绪并扫描，单 HTML 会话由 Rust 解析 `#cogx-meta`/`<title>` 得到默认标题后直接生成候选；扫描最多覆盖根目录与一级子目录：含 `index.html` 的目录识别为插件（含保留项 `__plugin_api` 的目录整目录拒绝），无 `index.html` 且 `meta.json` 与声明文件校验通过的目录识别为主题，两类条件同时满足时按插件处理；不识别 UI、CogX 合集与工作区模板；解压/扫描期间推送 `import.progress`；会话不存在、损坏或未就绪返回 `NOT_FOUND` / `INVALID_ARGUMENT`。
- `import.commit({ workspace_id, staging_ids, overrides? })`
  - 入参：`workspace_id` 必填；`staging_ids` 为暂存会话编号列表，可为空；`overrides` 可选，每项为 `{ staging_id, plugin_name?, title? }`，仅对单 HTML 会话生效。
  - 返回：`{ outcomes: ImportOutcomeView[] }`；每项含 `staging_id`、`source_name`、`ok`、`error_code`、`error_message`、`plugins`、`themes`。
  - 行为：按传入顺序串行导入；插件逐个清洗命名并在当前工作区已有插件之间追号，落盘 `.cogx/plugins/<plugin_name>/` 并自动添加到工作区（默认禁用）；主题按同一命名规则清洗并在工作区私有主题 `.cogx/themes/` 之间追号，落盘 `.cogx/themes/<theme_name>/`，不进入插件添加到工作区；单 HTML 会话若带 `plugin_name` 覆写，由 Rust 清洗并重名追号后作为最终目录名，若带 `title` 覆写，由 Rust 校验后写回 HTML 的 `#cogx-meta.title` 与 `<title>`；结果里的 `original_name` 始终是扫描出的原始名字，覆写只改变最终 `plugin_name` / `theme_name`；zip 与目录候选沿用扫描名，不提供二次改名，主题候选不接受覆写；没有候选时返回 `INVALID_ARGUMENT`（未检测到插件或主题，或插件目录含保留项 `__plugin_api`）；`overrides` 指向不在 `staging_ids` 中的编号、重复编号或非单 HTML 会话返回 `INVALID_ARGUMENT`；单项失败写入该项 outcome，不阻断其它项；推送 `import.progress`、`plugin.changed`；空列表直接返回空数组。
- `import.from_paths({ paths })`
  - 入参：`paths` 为本地绝对路径列表（目录、`.zip`、`.html`/`.htm`），最多 64 条；目录与 zip 可包含插件或主题。
  - 返回：`{ outcomes: ImportPathOutcomeView[] }`；每项含 `path`、`ok`、`staging_id?`、`error_code?`、`error_message?`。
  - 行为：由原生选择器点击选择文件或文件夹后使用；Rust 直接读盘创建就绪的暂存会话，不走 HTTP 上传；逐项返回成功/失败，成功项的 `staging_id` 继续交给 `import.prepare` 与 `import.commit`。
- `import.from_clipboard()`
  - 入参：无。
  - 返回：`{ paths: string[], text: string }`；`paths` 为剪贴板中复制的文件或目录路径列表，`text` 为剪贴板文本（HTML 或代码片段）。
  - 行为：由 Rust 直接读取系统剪贴板（Windows 经 PowerShell 读取文件列表与文本，macOS 读取文本），并写系统日志；调用方按内容分流：有路径时交给 `import.from_paths`，只有文本时作为原始 HTML 走 `api.import.upload_file` 暂存后再 `import.prepare`。

### permission

- `permission.list({ workspace_id, search?, sort?, order?, page?, page_size? })`
  - 入参：`workspace_id` 必填；其余可选字段控制搜索、排序（`default` / `id`，均按插件标识升序）与分页。
  - 返回：`{ items: PermissionRecordView[], page, page_size, total, has_more }`，每条为 `{ plugin_id, record: AuthRecord }`。
  - 行为：返回工作区已落盘授权记录（当前页）；未落盘插件不出现在列表里；搜索、排序与分页由 Rust 完成。
- `permission.get({ workspace_id, plugin_id })`
  - 入参：`workspace_id`、`plugin_id` 必填。
  - 返回：`AuthRecord`。
  - 行为：读取单个授权记录；文件缺失或损坏时由 Rust 返回默认记录（空授权、`quota_mb = 1024`）。
- `permission.save({ workspace_id, plugin_id, record })`
  - 入参：`record` 为完整的 `AuthRecord`（`network: string[]`、`workspace: { read: string[], write: string[] }`、`csp: { static: boolean }`、`quota_mb: number`），由前端在授权弹窗内组装用户编辑后的整份记录。
  - 返回：`AuthRecord`。
  - 行为：Rust 校验配额大于 0、归一化并去重网络主机与工作区授权目录（空串或 `.` 表示工作区根，拒绝越界与非法路径），校验通过后原子写盘并同步运行中实例配额，推送 `permission.changed` 与运行中插件的 `instance-change`（`auth` 变更）；非法主机、路径、配额返回 `INVALID_ARGUMENT`。
- `permission.entries({ workspace_id, path? })`
  - 入参：`workspace_id` 必填，`path` 为空表示工作区根。
  - 返回：`{ entries: WorkspaceFileEntry[] }`（目录在前按名称升序，字段 `path` / `name` / `is_directory`）。
  - 行为：列出授权文件树的直接子项，跳过点开头项与符号链接，供独立授权弹窗勾选目录或单文件。
- `view.open_permission({ workspace_id, plugin_id })`
  - 入参：`workspace_id`、`plugin_id` 必填。
  - 返回：`{ ok: true }`。
  - 行为：打开该插件的独立授权弹窗（修改配额、网络域名、工作区读写授权并保存），权限变更继续推送 `permission.changed` 与运行实例的 `instance-change`。

### theme

- `theme.list({ workspace_id?, search?, sort?, order?, page?, page_size? })`
  - 入参：不带 `workspace_id` 为控制中心视角，只含内置与全局主题；带 `workspace_id` 时追加该工作区私有主题；其余可选字段控制搜索、排序与分页。
  - 返回：`{ items: ThemeView[], base_preview: ThemePreviewView, page, page_size, total, has_more }`；每个 `ThemeView` 含 `preview` 色阶（`background`、`foreground`、`card`、`primary`、`primary_foreground`、`secondary`、`accent`、`muted`、`sidebar`、`border`、`chart`）。
  - 行为：扫描可用主题并由 Rust 从 `common.css` 提取色阶，按主题目录与文件指纹缓存解析结果；同时读取默认基调 `cogx-base.css` 返回 `base_preview`；搜索、排序与分页在 Rust 完成（默认按 `theme_id` 升序），是否内置、是否可删除与兼容性由前端完成。
- `theme.get({ workspace_id?, theme_id })`
  - 入参：`theme_id` 必填，`workspace_id` 可选。
  - 返回：`{ theme: ThemeView, readme: PluginReadme | null }`。
  - 行为：读取主题资源与说明书原文；主题不存在返回 `NOT_FOUND`；与 `list` 分开用于大列表按标识单独查看。
- `theme.select({ workspace_id?, theme })`
  - 入参：不带 `workspace_id` 设置控制中心主题；`theme` 空字符串表示清空。
  - 返回：`{ ok: true }`。
  - 行为：校验主题存在且与当前 UI 兼容后落盘并应用，推送 `theme.changed` 与 `theme.links_changed`；非法或不存在返回 `INVALID_ARGUMENT` / `NOT_FOUND`。
- `theme.save_schedule({ workspace_id?, schedule })`
  - 入参：不带 `workspace_id` 设置控制中心时间表；`schedule` 为 `ThemeScheduleConfig`。
  - 返回：`ThemeScheduleConfig`。
  - 行为：Rust 规范化并校验时间格式、主题存在性与 UI 兼容性，写入设置或工作区设置后立即按当前分钟套用一次；时间表读取直接使用 `settings.get` 的 `theme_schedule` 或工作区资源的 `preferences.theme_schedule`，不再提供独立的 `theme.schedule.get`。
- `theme.clone({ workspace_id, theme_id })`
  - 入参：`workspace_id`、`theme_id` 必填。
  - 返回：`ThemeView`。
  - 行为：把内置或全局主题复制为工作区私有主题，来源变为 `local`；源主题不存在或已是私有主题返回错误。
- `theme.delete({ workspace_id?, theme_id })`
  - 入参：不带 `workspace_id` 删除全局主题；`theme_id` 必填。
  - 返回：`{ ok: true }`。
  - 行为：删除前自动备份；删除后清空引用它的主题选择与时间表规则并推送变更；内置主题不可删除，返回 `NOT_SUPPORTED` / `INVALID_ARGUMENT`。
- `view.theme_context({ domain, workspace_id? })`
  - 入参：`domain` 取 `global` / `workshop` / `workspace`；`workspace_id` 为当前选中的工作区短 ID，非工作区域或未选中时省略。
  - 返回：`{ ok: true }`。
  - 行为：宿主窗口上报全域标签（CogX 设置、插件工坊与各工作区设置）当前所在域与工作区；Rust 记录控制中心主题上下文，上下文变化时立即向控制中心窗口推送 `theme.links_changed`，未变化时也会补推一次。`domain=workspace` 且提供 `workspace_id` 时控制中心使用该工作区主题，否则使用控制中心主题；主题注入始终由 Rust 主动推送，前端不再主动请求主题链接。

### ui

- `ui.list({ search?, sort?, order?, page?, page_size? })`
  - 入参：可选的搜索、排序与分页字段。
  - 返回：`{ items: UiView[], page, page_size, total, has_more }`。
  - 行为：扫描内置与全局 UI 资源，搜索、排序与分页由 Rust 完成（默认按 `ui_id` 升序）；当前启用 UI 从 `settings.get().settings.ui` 读取，是否内置由来源前缀判断。
- `ui.get({ ui_id })`
  - 入参：`ui_id` 必填。
  - 返回：`{ ui: UiView, readme: PluginReadme | null }`。
  - 行为：读取 UI 元数据与说明书原文；不存在返回 `NOT_FOUND`。
- `ui.select({ ui_id })`
  - 入参：`ui_id` 必填。
  - 返回：`{ ok: true }`。
  - 行为：校验 UI 包入口文件；切换 `host_root`、清空控制中心与全部工作区的主题选择及时间表、重载所有窗口；失败时回写内置默认 UI、弹系统提示并返回错误。
- `view.open_control_settings({ workspace_id, plugin_id?, preset_id?, panel? })`
  - 入参：`workspace_id` 必填；`plugin_id` 可选，用于定位插件；`preset_id` 可选，用于定位分屏预设；`panel` 可选，取工作区菜单标识（`prefs`、`theme`、`files`、`running`、`plugins`、`presets`、`dock`、`import`、`data`、`trash`），缺省 `prefs`；定位插件配置或授权时传 `panel = "config"` / `"permissions"` 并带 `plugin_id`。
  - 返回：`{ ok: true }`。
  - 行为：Rust 先把控制中心主题上下文切到目标工作区（首次 HTML 直接注入该工作区主题；控制中心已打开时同步推送 `theme.links_changed`），再向控制中心推送 `view.settings_requested` 定位数据并请求打开控制中心窗口；控制中心未打开时先暂存，待控制中心连接后补发。前端跳转表按 `panel` 切到对应工作区页面，带 `plugin_id` 时切到插件管理页并在插件列表刷新后打开该插件的独立详情窗口（不再展开卡片或高亮），带 `preset_id` 时切到分屏预设页并高亮定位目标预设。
- `view.open_workshop()`
  - 入参：无。
  - 返回：`{ ok: true }`。
  - 行为：打开控制中心并定位到 CogX 工坊首页；把控制中心主题上下文切回全局，推送 `view.settings_requested`（`panel = "workshop-home"`）与 `theme.links_changed` 后请求打开控制中心窗口。

宿主托盘菜单、窗口标题与系统原生提示文案由 Rust 从 `@cogx/i18n` 共享字典读取，不再通过宿主 API 由前端推送。

### helper

AI 助手文档域：读取随包内置的四份 Markdown 文档，把合并后的提示词写入系统剪贴板，并把插件类型声明下载到系统下载目录。

- `helper.docs()`
  - 入参：无。
  - 返回：`{ docs: HelperDocView[] }`；每项为 `{ file_name, content }`，顺序固定为 `helper.md`、`cogx.md`、`plugin-api.md`、`theme.md`。
  - 行为：读取 `assets/doc` 下四份文档原文，供 AI 助手页面做只读 Markdown 预览；任一文件缺失返回 `INTERNAL`。
- `helper.copy_prompt()`
  - 入参：无。
  - 返回：`{ chars, doc_count }`；`chars` 为写入剪贴板的字符总数，`doc_count` 为合并文档份数（固定 4）。
  - 行为：由 Rust 按固定顺序拼接四份文档；在 `helper.md` 正文后追加 `## 当前运行环境`（操作系统、界面语言）与 `## 当前工作区路径`（已登记工作区名称与磁盘路径，没有时写明“暂无已登记工作区”），再写入系统剪贴板（Windows 经 PowerShell `Set-Clipboard`，macOS 用 `pbcopy`，Linux 依次尝试 `wl-copy` / `xclip` / `xsel`）；失败返回对应错误并记系统日志。
- `helper.download_types()`
  - 入参：无。
  - 返回：`{ path, bytes }`；`path` 为保存后的完整路径，`bytes` 为写入字节数。
  - 行为：读取随包资源 `plugin-api/cogx.d.ts`（发布态由启动解压落到 `~/.cogx_global/assets/plugin-api/cogx.d.ts`，开发态直接读仓库 `assets/`），由平台能力层解析当前用户下载目录（主目录下 `Downloads`，不存在时自动创建），写入同名文件 `cogx.d.ts` 并直接覆盖已有文件；成功后写 `helper.download_types` 系统日志（`SAVED`，记录字节数与保存路径）；随包声明缺失或写入失败返回 `INTERNAL`。

### shortcut

- `shortcut.list()`
  - 入参：无。
  - 返回：`{ global: ShortcutBinding[], in_app: ShortcutBinding[], events: ShortcutEventView[], conflicts: ShortcutConflictView[] }`；`ShortcutBinding` 为 `{ accelerator, events, enabled }`，`accelerator` 为空表示尚未绑定组合键的占位行或已清除快捷键的行，`events` 为该快捷键同时触发的事件标识列表；`events` 为可绑定事件目录，每项含 `id`、`scope`（`global` / `in_app`）、`group`（`host` / `workspace` / `plugin`）、`title`、`description`、`recommended`、`plugin_id`、`plugin_name`；`conflicts` 为运行时全局热键注册失败状态 `{ accelerator, reason }`。
  - 行为：读取 `~/.cogx_global/shortcuts.json` 当前绑定、Rust 静态事件目录与当前已加载工作区中插件声明的全局事件。
- `shortcut.update({ global?, in_app? })`
  - 入参：两组绑定行均可选，至少传一组；每行 `{ accelerator, events, enabled }`。
  - 行为：`accelerator` 为空表示尚未绑定的占位行或已清除快捷键的行，允许保存且不参与重复校验、系统热键注册与窗口匹配；非空组合键行校验组合键格式（修饰键 + 合法键名）、全局行必须含修饰键、拒绝系统保留组合与同组重复组合键（非 macOS 上 `Mod` 与 `Ctrl` 是同一个物理键，同一组合键不能同时写两者，同组内两者视作重复）、至少需要一个事件且 `events` 必须存在于对应作用域目录；先写盘再返回最新 `ShortcutListResult`；全局行变化后重新注册/注销系统热键并把注册失败写入 `conflicts`；成功后推送 `shortcut.changed`。插件不可用（未加载工作区、禁用或卸载）时，仅引用其事件的全局行不注册系统热键；工作区加载/关闭与插件状态变化后宿主自动重新同步并推送 `shortcut.changed`。
- `shortcut.reset()`
  - 入参：无。
  - 行为：全局行清空、应用内行恢复工作区主窗预置默认值，写盘并重新同步系统热键，返回最新列表并推送 `shortcut.changed`。

### window

宿主窗口自绘标题栏使用的窗口控制；作用于调用方当前窗口，`window.open_devtools` 可指定目标窗口。

- `window.minimize()`
  - 入参：无。
  - 返回：`{ ok: true }`。
  - 行为：最小化当前宿主窗口；无窗口层返回 `NOT_SUPPORTED`，窗口不存在返回 `NOT_FOUND`。
- `window.toggle_maximize()`
  - 入参：无。
  - 返回：`{ maximized: boolean, platform: string }`；`platform` 取 `macos` / `windows` / `linux` / `other`。
  - 行为：切换当前宿主窗口最大化与还原，返回切换后的状态与平台标识。
- `window.close()`
  - 入参：无。
  - 返回：`{ ok: true }`。
  - 行为：关闭当前宿主窗口，走各窗口既有的关闭收尾流程。
- `window.start_dragging()`
  - 入参：无。
  - 返回：`{ ok: true }`。
  - 行为：开始拖动当前宿主窗口，由标题栏按下事件触发。
- `window.start_resize_dragging({ direction })`
  - 入参：`direction` 取 `north` / `south` / `east` / `west` / `north_east` / `north_west` / `south_east` / `south_west`，对应窗口四边与四角。
  - 返回：`{ ok: true }`。
  - 行为：由页面自绘边缘热区发起窗口缩放；独立 Dock 等无边框透明窗口没有系统可拖拽边缘，由前端四边四角透明热区调用该接口，最小尺寸仍受窗口层约束。
- `window.set_always_on_top({ always_on_top })`
  - 入参：`always_on_top` 布尔值。
  - 返回：`{ ok: true }`。
  - 行为：设置当前宿主窗口置顶状态，供独立 Dock 窗口标题栏置顶按钮使用。
- `window.get_state()`
  - 入参：无。
  - 返回：`{ maximized: boolean, platform: string }`。
  - 行为：读取当前宿主窗口最大化状态与平台标识；标题栏据此决定是否画最小化/最大化按钮。
- `window.open_devtools({ window_label? })`
  - 入参：`window_label` 可选；省略或为空时打开调用方当前窗口。
  - 返回：`{ ok: true }`。
  - 行为：打开指定宿主窗口或插件窗口的开发者工具；无法确定窗口标签时返回 `INVALID_ARGUMENT`。

### preset

- `preset.list({ workspace_id, search?, sort?, order?, page?, page_size? })`
  - 入参：`workspace_id` 必填；其余可选字段控制搜索、排序与分页。
  - 返回：`{ items: PresetView[], page, page_size, total, has_more }`。
  - 行为：按持久化清单顺序返回分屏预设资源（当前页）；搜索、排序与分页由 Rust 完成。
- `preset.get({ workspace_id, preset_id })`
  - 入参：`workspace_id`、`preset_id` 必填。
  - 返回：`PresetView`。
  - 行为：读取单个预设资源；不存在返回 `NOT_FOUND`；独立于列表用于大列表场景。
- `preset.save({ workspace_id, preset })`
  - 入参：`preset` 为 `PresetInput`，`preset_id` 为空表示新建。
  - 返回：`PresetView`。
  - 行为：Rust 归一化布局槽位并校验名称；写入 `presets.json` 后推送 `preset.changed`；非法布局返回 `INVALID_ARGUMENT`。
- `preset.delete({ workspace_id, preset_id })`
  - 入参：`workspace_id`、`preset_id` 必填。
  - 返回：`{ removed: boolean }`。
  - 行为：删除预设记录，关闭其承载窗口、清理运行实例的预设归属与壁纸槽位并移除预设标签；插件实例本身继续运行；推送 `preset.changed` 与 `plugin.changed`。
- `preset.run({ workspace_id, preset_id, mode? })`
  - 入参：`workspace_id`、`preset_id` 必填；`mode` 可选，取 `dock` / `solo` / `wallpaper`，缺省沿用预设保存的打开方式。
  - 返回：`PresetView`。
  - 行为：`dock` / `solo` 以临时承载模式运行预设，不修改预设保存的默认打开方式，按槽位恢复并唤起对应插件实例，已打开时聚焦已有窗口或按目标模式重启；`wallpaper` 走全局壁纸槽位轮转，以壁纸窗口渲染预设面板槽位；重置或恢复失败按 Rust 规则返回错误。
- `preset.close({ workspace_id, preset_id })`
  - 入参：`workspace_id`、`preset_id` 必填。
  - 返回：`PresetView`。
  - 行为：关闭分屏预设：撤销预设能力令牌、终止归属该预设的插件实例、独立预设窗请求关闭并广播 `preset.changed` / `plugin.changed`。
- `preset.reopen({ workspace_id, preset_id, plugin_id })`
  - 入参：三个字段均必填。
  - 返回：`{ ok: true }`。
  - 行为：槽位占位页请求重新打开插件；插件已运行时先弹确认窗，用户确认后保留令牌重启到该槽位，取消则不做变更。

### dock

- `dock.get({ workspace_id })`
  - 入参：`workspace_id` 必填。
  - 返回：`DockConfig`（含 `detached`、`edge`、`items`、`hidden` 可见性隐藏集合、`transparent`、`titlebar`、`categories` 自定义分类、`category_order` 分类标签顺序、`assignments` 条目自定义分类单选独占归属）。
  - 行为：读取工作区 `dock.json`；缺失时返回默认配置（`transparent` 为 `true`、`titlebar` 为 `false`、`category_order` 为默认 4 个分类：`plugin` / `weblet` / `preset` / `launcher`）；加载时清洗非法排序项、分类与归属，补齐缺失的默认分类顺序，旧数据里的 `hidden` 分类标识会被丢弃（隐藏只作可见性开关，不是分类）。
- `dock.save({ workspace_id, dock })`
  - 入参：`dock` 为 `DockConfig`；`items` 与 `hidden` 支持 `plugin` / `preset` / `launcher` 三类条目；`categories` 为自定义分类（名称 1–32 字符、标识不可占用默认分类标识）；`category_order` 为默认分类与自定义分类标识的混排顺序；`assignments` 为条目到自定义分类的单选独占归属（命中时条目只属于该自定义分类，否则按类型归入默认分类）。
  - 返回：`DockConfig`。
  - 行为：校验并落盘插件坞配置并推送 `dock.changed`；`detached` 由 `false` 变 `true`（拆成独立窗口）时只按需加载工作区运行时（延迟主窗，不唤醒主窗）、签发独立窗令牌并打开 `dock.html`；由 `true` 变 `false`（停靠到工作区侧边栏）时关闭独立窗并唤醒或聚焦工作区主窗；已拆出时修改 `transparent` / `titlebar` 会实时应用到现有独立窗（系统标题栏与边框、透明背景与 CSS 自绘毛玻璃/不透明背景），`transparent` 默认 `true`、`titlebar` 默认 `false`；独立窗口可在主窗关闭后继续运行。

### backup

- `backup.list({ workspace_id?, kind?, target_id?, page?, page_size? })`
  - 入参：可选按工作区、类别（`plugin` / `theme`）与目标标识过滤；不带 `workspace_id` 时同时返回全局主题备份；`page` 从 1 开始，默认 1；`page_size` 默认 30，范围 1–200。
  - 返回：`{ items: BackupView[], page, page_size, total, has_more }`。
  - 行为：扫描插件与主题备份索引，由 Rust 按插件优先、工作区、目标标识、时间倒序与名称倒序排序并分页；每项含 `in_use`（插件运行中或主题当前选中时不可回退）；前端只按返回顺序分组展示。
- `backup.restore({ kind, workspace_id?, target_id, name })`
  - 入参：插件备份必带 `workspace_id`，主题备份不带 `workspace_id` 表示全局主题；`name` 为备份目录名。
  - 返回：`{ restored: boolean }`。
  - 行为：按目标执行恢复：插件恢复前先停止该插件当前运行实例（若正在运行），再为当前版本创建快照并覆盖；主题恢复前先把当前主题切回 UI 默认主题（`theme = ""`）并推送主题变更，再恢复目标快照并广播 `theme.changed` 与 `theme.links_changed`；完成后刷新相关资源与运行状态。
- `backup.delete({ kind, workspace_id?, target_id, name })`
  - 入参：插件备份必带 `workspace_id`，主题备份可不带 `workspace_id`；`name` 为备份目录名。
  - 返回：`{ deleted: boolean }`。
  - 行为：删除单份备份快照目录并重写备份索引，不影响其它快照。
- `backup.cleanup({ kind, workspace_id?, target_id, keep_count?, older_than_days? })`
  - 入参：`keep_count` 与 `older_than_days` 至少传一个（按条数保留或按天数清理）。
  - 返回：`{ deleted_backups, freed_bytes }`。
  - 行为：插件与主题共用同一套清理规则，删除过期备份并释放空间。

### wallpaper

全局显示器壁纸槽位：状态持久化在 `~/.cogx_global/wallpaper.json`，不随工作区走。每个显示器全局只运行一个壁纸窗口，每个插件/分屏预设同时只保留最后启动的显示器；同一插件只有单一运行实例，壁纸模式与 Dock / Solo 互斥。所有方法返回最新 `{ items: WallpaperSlotView[] }`，按显示器序号（主显示器为 1，其余按坐标排序）排列，字段含显示器信息、当前目标 `target`（`{ workspace_id, kind: "plugin" | "preset", target_id }`）、所属工作区名称、目标标题与 `running` 状态。不再提供缩放比例，页面自行按 `100vw` / `100vh` 适配。插件管理、右键菜单等「以wallpaper模式运行」快捷入口不再单设方法，统一由 `plugin.run({ mode: "wallpaper" })` 与 `preset.run({ mode: "wallpaper" })` 触发全局槽位轮转。

- `wallpaper.list()`
  - 入参：无。
  - 返回：`{ items: WallpaperSlotView[] }`。
  - 行为：枚举当前全部显示器并合并全局槽位配置、工作区与目标标题以及实际运行状态。
- `wallpaper.update({ display_id, target? })`
  - 入参：`display_id` 必填；`target` 为 `{ workspace_id, kind, target_id }`，不传或 `null` 清空选择。
  - 返回：`{ items }`。
  - 行为：校验目标存在且可运行（插件：已安装、已添加到工作区且启用、非 Weblet；预设：存在）；若该显示器正在运行且目标变化先停止旧壁纸并关闭窗口，新目标写为停止状态；推送 `workspace.changed`。
- `wallpaper.start({ display_id })`
  - 入参：显示器稳定标识必填；显示器不存在返回 `NOT_FOUND`。
  - 返回：`{ items }`。
  - 行为：不要求插件已启动或工作区主窗已打开；按需加载工作区运行时并以正常插件实例运行在壁纸模式（分屏预设则以预设壁纸窗口渲染面板槽位），在显示器桌面层打开全屏无边框窗口；同一目标在其他显示器运行或插件处于 Dock/Solo 时先停止旧实例，最后启动的保留；启动后落盘 `running=true`。
- `wallpaper.stop({ display_id })`
  - 入参：显示器稳定标识必填。
  - 返回：`{ items }`。
  - 行为：终止该显示器的壁纸实例、关闭壁纸窗口并保留槽位选择，仅将运行标记置假；推送 `workspace.changed`。

### trash / log / cache / settings / system / source

- `trash.list({ workspace_id, search?, sort?, order?, page?, page_size? })`
  - 入参：`workspace_id` 必填；其余可选字段控制搜索（条目名与原路径）、排序（`default` 删除时间倒序 / `name` / `size` / `deleted`）与分页；`page` 从 1 开始，默认 1；`page_size` 默认 30，范围 1–200。
  - 返回：`{ items: TrashEntryView[], total_bytes, warn_bytes, page, page_size, total, has_more }`。
  - 行为：由 Rust 完成搜索、排序与分页（默认按删除时间倒序、条目名升序），同时返回全量占用 `total_bytes` 与标黄提醒阈值常量 `warn_bytes`；前端只展示与比较阈值。
- `trash.delete({ workspace_id, path })`
  - 入参：`path` 为工作区内相对路径。
  - 返回：`TrashEntryView`。
  - 行为：把文件或目录移入 `.cogx/trash/` 并记录原路径；路径越界、点文件、符号链接等由 Rust 拒绝。
- `trash.restore({ workspace_id, trash_name })`
  - 入参：`trash_name` 为回收站条目名。
  - 返回：`TrashEntryView`。
  - 行为：按原路径复原，原位被占用时不覆盖并返回错误；条目不存在返回 `NOT_FOUND`。
- `trash.purge({ workspace_id, trash_name })`
  - 入参：`trash_name` 为回收站条目名。
  - 返回：`{ removed: boolean }`。
  - 行为：彻底删除单个条目；不存在返回 `removed: false`。
- `trash.empty({ workspace_id })`
  - 入参：`workspace_id` 必填。
  - 返回：`{ removed: number }`。
  - 行为：清空回收站并返回删除条目数。
- 日志筛选共享类型 `LogFilter` 字段：`log_type?`（`system` / `startup` / `usage`）、`levels?`、`workspace_id?`、`plugin_id?`、`partition?`（`core` / `window` / `web` / `plugin`）、`source?`（插件来源标识）、`plugin_search?`（匹配插件标识或消息文本）、`from_date?` / `to_date?`（`YYYY-MM-DD`）；全部为空表示不过滤。
- `log.list({ filter, page?, page_size? })`
  - 入参：`filter` 为 `LogFilter`（必填，可传空对象 `{}`）；`page` 从 1 开始，默认 1；`page_size` 默认 30，范围 1–1000。
  - 返回：`{ items: LogEntryView[], page, page_size, total, has_more }`；每条含 `partition` 与原始 `raw` JSON。
  - 行为：由 Rust 做筛选、按时间倒序排序与分页；非法筛选参数返回 `INVALID_ARGUMENT`。
- `log.filters()`
  - 入参：无。
  - 返回：`{ log_types, levels, workspace_ids, sources, partitions }`，全部由 Rust 扫描日志汇总。
  - 行为：提供全局日志筛选下拉框全部选项。
- `log.export({ filter })`
  - 入参：`filter` 为 `LogFilter`，与 `log.list` 共用同一套筛选字段，不分页。
  - 返回：`{ path, count, bytes }`。
  - 行为：把当前筛选结果（全部分页）导出为 `~/.cogx_global/logs/exports/` 下的 JSONL 文件，返回导出路径、条数与字节数，并写系统日志。
- `log.reveal({ target? })`
  - 入参：`target` 可选，取 `root`（日志根目录，缺省）或 `exports`（导出目录）。
  - 返回：`{ ok: true }`。
  - 行为：确保目标目录存在并在系统文件管理器中打开；供「打开日志目录」与导出后的「打开日志导出目录」按钮共用。
- `log.cleanup({ filter })`
  - 入参：`filter` 为 `LogFilter`，与 `log.list` / `log.export` 完全一致的筛选字段，不分页。
  - 返回：`{ deleted_entries, deleted_files, freed_bytes }`；`deleted_entries` 为逐条清理掉的日志条数，`deleted_files` 为整文件清空删除数。
  - 行为：严格按筛选条件逐条清理全部匹配日志（影响所有分页）：匹配行删除、未匹配行与损坏行原样保留并按原顺序写回，整文件均匹配时删除文件；由日志写线程先刷盘并释放文件句柄再执行清理，避免 Windows 占用与并发写入冲突；日期格式非法或起止倒置返回 `INVALID_ARGUMENT`；空筛选等价于清理全部日志。
- `cache.list({ status?, search?, page?, page_size? })`
  - 入参：`status` 可选（按会话状态筛选）、`search` 可选（匹配会话编号或来源名称）、`page` 从 1 开始默认 1、`page_size` 默认 30 范围 1–200。
  - 返回：`{ cache_root, items: ImportSessionView[], total_bytes, launcher_cache: LauncherCacheView, page, page_size, total, has_more }`；`launcher_cache` 含 `count`（扫描应用数）、`size_bytes`（缓存目录占用）与 `updated_at`（最近扫描时间，Unix 毫秒，未扫描为 0）。
  - 行为：扫描全局缓存根目录与导入会话，损坏会话也保留一条记录；由 Rust 完成状态/关键字筛选、按最近更新时间倒序、会话编号升序排序并分页；`total_bytes` 为全量导入会话占用加程序启动器扫描缓存（`cache/launchers/`）占用；页面上保留的“再次导入”复用 `import.prepare` / `import.commit`。
- `cache.clean({ staging_ids?, clear_all?, clear_launchers? })`
  - 入参：`staging_ids`、`clear_launchers` 与 `clear_all` 至少给一项；`clear_all: true` 清空缓存目录（含程序启动器扫描快照与图标）；`clear_launchers: true` 只清理 `cache/launchers/` 缓存快照与图标。
  - 返回：`{ removed_sessions, freed_bytes }`。
  - 行为：`clear_all` 优先并清空整个缓存目录，随后清空内存中的扫描快照状态；否则可同时清理指定导入会话与程序启动器扫描缓存（扫描缓存清理成功计 1 条并累加释放字节）；清理扫描缓存不会改动 `launchers.json` 中的程序列表与编辑/隐藏状态，仅让 `scanned` 回到 false 以便下次进入页面重新扫描；会话编号非法直接拒绝且不删除任何目录。
- `settings.get()`
  - 入参：无。
  - 返回：`GlobalSettings`。
  - 行为：返回完整全局设置（缺失字段启动时已补齐写回）；含 `language`、`ui`、`theme`、`theme_schedule`、`startup`（`StartupPreferences`：`open_control_center` 与启用的 `entries`，每条含 `workspace_id`、可选 `target` 与 `enabled`）、网络代理、开发者模式与侧栏展开宽度 `control_sidebar_width`、`workspace_sidebar_width`（默认 220 / 240，范围 180–420）；侧栏与分区展开/收起状态只保存在当前窗口，不落盘。
- `settings.update({ startup?, exit_mode?, network_proxy?, developer_mode?, language?, control_sidebar_width?, workspace_sidebar_width? })`
  - 入参：全部可选；`startup` 为完整 `StartupPreferences`（`open_control_center` 与条目列表），条目 `target` 可空表示只启动工作区主窗；`network_proxy` 传 `null` 清空代理；`language` 取 `zh-cn` / `en`，不传表示不改；侧栏宽度超出 180–420 时由 Rust 夹取到范围内。
  - 返回：`GlobalSettings`。
  - 行为：字段缺省保持不变；启动时按 `startup.entries` 中启用项依次打开目标：无目标打开工作区主窗，插件目标按默认形态启动（Dock 连带主窗，Solo/壁纸可绕过主窗），预设目标按预设模式启动；任一目标不存在或启动失败、或 `open_control_center` 为真时显示控制中心，全部未启用或为空时也显示控制中心；写盘成功后写系统日志并返回最新设置；`language` 变化时刷新托盘菜单与窗口标题并向宿主窗口广播 `language.changed`、向运行中插件广播 `instance-change`；`developer_mode` 变化时广播 `developer_mode.changed` 并向顶层插件页面推送 `_cogx_developer`；`control_sidebar_width`、`workspace_sidebar_width` 用于控制中心与工作区主窗侧栏宽度持久化，不依赖浏览器本地存储；代理格式非法由 Rust 拒绝。
- `system.get_autostart()` / `system.set_autostart({ enabled })`
  - 入参：`set` 需要 `enabled` 布尔值。
  - 返回：`{ enabled: boolean }`。
  - 行为：读写操作系统开机自启状态；`set` 立即生效并写系统日志。
- `system.get_proxy()`
  - 入参：无。
  - 返回：`{ proxy: string | null }`。
  - 行为：读取系统手动 HTTP/HTTPS 代理（Windows 注册表 `Internet Settings`、macOS `scutil --proxy`、其它平台环境变量），供全局管理 → 网络代理页填入输入框；CogX 代理设置只作用于 Rust 侧请求，WebView 跟随系统代理。
- `view.open_detail({ workspace_id, kind, target_id, title? })`
  - 入参：`workspace_id` 必填；`kind` 为 `DetailKind` 枚举（`plugin` / `preset` / `theme` / `ui`）；`target_id` 为目标标识（新建分屏预设为空字符串）；`title` 为目标显示名称，后端与工作区名拼成窗口标题。
  - 返回：`{ ok: true }`。
  - 行为：校验工作区与目标后向窗口层发送 `OpenDetail` 请求并记录 `view.open_detail` 系统日志，按工作区、类型与目标哈希创建或聚焦单例 `detail.html` 独立窗口（插件详情、分屏预设编辑/详情、主题/UI 说明书共用）；详情窗口跟随工作区主题、始终显示在任务栏。
- `launcher.list()` / `launcher.scan()`
  - 入参：无。
  - 返回：`{ items: LauncherView[], hidden: LauncherView[], scanned: boolean, scanned_at: number | null }`；`items` 不含隐藏项，`hidden` 为隐藏的扫描程序，`scanned` 表示扫描缓存快照是否存在，`scanned_at` 为最近扫描时间（Unix 毫秒）。
  - 行为：`list` 直接读取 `~/.cogx_global/launchers.json`（内置启动器按平台命名为资源管理器/访达与终端、落盘的扫描程序副本与手动添加项，过滤隐藏标记为 true 的项），不触发系统扫描；`scan` 先清掉 `~/.cogx_global/cache/launchers/` 旧缓存快照与图标，重新扫描系统应用（Windows 开始菜单快捷方式、注册表卸载项、UWP 应用与 Steam 库，过滤与内置资源管理器重复的 `explorer.exe`；macOS `/Applications`、`~/Applications` 与 Steam 库；Linux 桌面入口），同目标程序合并为一条并追加来源（`sources` 数组，如同时来自注册表与 Steam），把应用图标提取为 PNG 缓存到 `cache/launchers/icons/`、合并后的扫描结果写入 `cache/launchers/launchers.json`，再与 `launchers.json` 的扫描记录做增删对比：扫描中消失的移除、新增的加入、已有记录保留用户修改（名称、图标、参数、能力）与隐藏状态，手动添加项不参与对比（扫描结果中与手动项同目标的程序跳过）；成功提取图标的扫描项 `icon` 为 `/__cogx_launcher_icon/<launcher_id>.png`（宿主域只读图标路由，读取缓存目录中的 PNG）；无窗口层的测试环境只返回内置与手动项。前端首次进入程序启动器页且 `scanned = false` 时自动触发一次扫描；工作区插件坞在 `scanned = false` 时也会自动扫描一次；工作区打开目录与文件打开方式在命中 `scan.` 标识且列表中缺失时才触发一次按需扫描。
- `launcher.launch({ launcher_id })`
  - 入参：`launcher_id` 必填。
  - 返回：`{ ok: true }`。
  - 行为：按标识解析启动器（扫描项在列表中缺失时按需扫描），直接启动对应软件（不附带文件或目录路径）：UWP 走 `shell:AppsFolder`，目录项交给系统文件管理器打开，`.app` / 可执行文件 / 快捷方式直接启动；内置启动器需要目标路径，返回 `INVALID_ARGUMENT`；启动器不存在或已隐藏返回 `NOT_FOUND`；供插件坞的程序启动器条目点击使用。
- `launcher.add({ path, name? })`
  - 入参：`path` 为 `.lnk` / `.exe` / `.app` / `.desktop` 或目录；`name` 可选自定义名称。
  - 返回：`LauncherView`。
  - 行为：解析路径得到名称、图标、参数与能力推断，并尝试把应用图标缓存为 PNG（成功时 `icon` 为宿主图标路由）；同目标已存在返回 `INVALID_ARGUMENT`；写入 `~/.cogx_global/launchers.json` 的 `custom`。
- `launcher.update({ launcher_id, name?, icon?, args?, open_directory?, open_files? })`
  - 入参：`launcher_id` 必填，其余为可选补丁；`open_files` 为后缀数组（`*` 表示任意文件，空数组表示不能打开文件）。
  - 返回：`LauncherView`。
  - 行为：直接修改 `launchers.json` 中对应的手动项或扫描程序记录并落盘，返回最新视图；`args` 支持 `{path}` 占位符；内置项不可修改返回 `INVALID_ARGUMENT`，不存在返回 `NOT_FOUND`。
- `launcher.delete({ launcher_id })`
  - 入参：`launcher_id` 必填。
  - 返回：`{ removed: boolean }`。
  - 行为：手动项从 `custom` 移除（真正删除），扫描程序把落盘记录的 `hidden` 标记置为 true（界面称「隐藏」，之后不出现在列表与任何打开方式下拉框中，用户修改保留）；内置项拒绝删除并返回 `INVALID_ARGUMENT`。
- `launcher.unhide({ launcher_id })`
  - 入参：`launcher_id` 必填。
  - 返回：`{ removed: boolean }`；原本未隐藏返回 `removed: false`。
  - 行为：把扫描程序记录的 `hidden` 标记改回 false 并落盘，恢复出现在程序启动器列表与打开方式下拉框中。
- `source.list({ search?, sort?, order?, page?, page_size? })`
  - 入参：可选的搜索、排序（`default` / `id` / `name` / `updated`）与分页字段。
  - 返回：`{ items: MountSourceView[], page, page_size, total, has_more }`。
  - 行为：列出挂载源及当前扫描到的插件、主题与 UI 包摘要（当前页）；`MountSourceView` 含 `source_id`、`title`、`path`、`available`、`plugins`、`themes`、`uis`、`created_at` 与 `updated_at`。搜索匹配源名称、来源标识、目录路径及插件/主题/UI 名称，排序与分页由 Rust 完成（默认按 `source_id` 升序，`order` 可反转任意排序键）；目录不可用时保留上次结果；含 7 个页面入口的目录按 UI 包识别，不重复计入插件。
- `source.register({ path, title? })`
  - 入参：`path` 为本地目录路径，空白或非法目录被拒绝；`title` 可选，首次登记时作为源名称（最长 80 个字符）。
  - 返回：`MountSourceView`。
  - 行为：登记挂载源并重新扫描全部已打开工作区，推送插件变更与日志；新登记源未传 `title` 时默认以目录最后一段作为 `title`，重复登记忽略新的 `title` 并保留已有名称（名称登记后不可再修改）。
- `source.scan({ source_id })`
  - 入参：`source_id` 必填。
  - 返回：`MountSourceView`。
  - 行为：重新扫描指定挂载源（插件、主题与 UI 包）并刷新已打开工作区；来源不存在返回 `NOT_FOUND`。
- `source.rename({ source_id, title })`
  - 入参：`source_id` 必填；`title` 去掉首尾空白后不能为空，最长 80 个字符。
  - 返回：`MountSourceView`。
  - 行为：只修改登记文件里的 `title` 字段并返回最新视图，不重新扫描目录、不改变 `updated_at`、不动挂载目录与工作区数据。
- `source.reveal({ source_id })`
  - 入参：`source_id` 必填。
  - 返回：`{ ok: true }`。
  - 行为：在系统文件管理器中打开挂载源登记目录。
- `source.remove({ source_id })`
  - 入参：`source_id` 必填。
  - 返回：`{ removed: boolean }`。
  - 行为：前端在确认取消登记前要求先手动终止该源全部运行插件；Rust 侧删除登记并结束该来源残留运行实例，保留挂载目录与工作区数据；随后重扫已打开工作区。

### workshop

- `workshop.publish_view()`
  - 入参：无。
  - 返回：`{ sources: WorkshopSourceOption[], candidates: WorkshopPublishCandidate[] }`。
  - 行为：`sources` 只列出已登记的 GitHub 源（开发源/挂载源不出现在发布源列表）；`candidates` 扫描全部已登记工作区的私有插件与挂载源插件，不绑定单个工作区（`workspace_id` 仅工作区私有插件有值）。候选只读读取 `#cogx-meta`、权限用途摘要与字段行号，不修改插件代码；无标题或版本不是 SemVer 的候选标记问题。
- `workshop.github_sources()`
  - 入参：无。
  - 返回：`{ items: WorkshopGithubSourceView[] }`；每项含 `source_id`、`title`、`description`、`author`、`repo`、`entry_count` 与 `updated_at`。
  - 行为：读取已登记的 GitHub 源快照，供工坊 Github 源标签页、登记弹窗与发布源列表展示；不联网。
- `workshop.github_source_detail({ source_id })`
  - 入参：`source_id` 必填。
  - 返回：`{ source: WorkshopGithubSourceView, entries: WorkshopGithubEntryView[], readme: string | null }`；条目含 `kind`（`plugin` / `theme` / `ui`）、`id`、`title`、`description`、`version`、`url`、`sha256` 与 `keywords`；`readme` 为仓库默认分支根目录 `README.md` 原文，缺失或读取失败为 `null`。
  - 行为：重新拉取该源仓库的 `cogx-source.json` 并校验，刷新来源快照后返回最新条目列表与 `README.md`；源不存在返回 `NOT_FOUND`，拉取或校验失败返回诊断错误。
- `workshop.source_check_repo({ repo })`
  - 入参：`repo` 为 GitHub 仓库地址（`owner/repo` 或仓库链接）。
  - 返回：`WorkshopSourceRepoCheckResult`：`source_id`、`repo`、`has_manifest`、`title`、`description`、`author`、`entry_count`、`updated_at` 与 `source_json`（已有清单时为规范化 JSON）。
  - 行为：归一化仓库地址并校验仓库存在且公开可访问；检查默认分支根目录是否已有 `cogx-source.json`，有则解析校验并返回清单摘要与规范化内容，没有则返回 `has_manifest: false`；不落盘登记。
- `workshop.open_github_new_repo()`
  - 入参：无。
  - 返回：`{ ok: true }`。
  - 行为：调用系统默认浏览器打开 `https://github.com/new`，供创建插件源第 2 步使用。
- `workshop.open_github_repo({ repo })`
  - 入参：`repo` 为 GitHub 仓库地址。
  - 返回：`{ ok: true }`。
  - 行为：归一化仓库地址后调用系统默认浏览器打开 `https://github.com/<owner>/<repo>`，用于尚未登记的仓库提交指引。
- `workshop.source_prepare({ repo, title, description?, author? })`
  - 入参：`repo` 为 GitHub 仓库地址（`owner/repo` 或仓库链接），`title` 为源名称且必填；`description`、`author` 选填。
  - 返回：`{ source_id, repo, has_existing, source_json, title, description, author, entry_count }`。
  - 行为：校验必填项与仓库格式（空值或格式非法返回 `INVALID_ARGUMENT`），归一化仓库并计算 `github-<32hex>`；校验 GitHub 仓库存在且为公开可访问仓库（不存在或私有返回 `NOT_FOUND`）；拉取仓库默认分支 `cogx-source.json`，已有则校验并保留并返回 `has_existing: true`，没有则生成初始空清单；不向 GitHub 写入任何内容。
- `workshop.source_test({ repo })`
  - 入参：`repo` 必填。
  - 返回：`WorkshopSourceTestResult`。
  - 行为：匿名拉取公开仓库默认分支 `cogx-source.json` 并严格校验，只返回测试结果，不落盘登记；失败返回包含访问 URL、HTTP 状态码或 JSON 校验细节的诊断错误。
- `workshop.source_register({ repo })`
  - 入参：`repo` 必填。
  - 返回：`WorkshopSourceTestResult`。
  - 行为：重新拉取并校验仓库 `cogx-source.json`，成功后登记或刷新 `sources/github-<32hex>.json` 快照（含条目明细与关键词，供工作区插件列表展示与安装）并加入工坊源列表（成为发布本地插件可选的目标源与 Github 源标签页项）。
- `workshop.publish_prepare({ source_id, plugins })`
  - 入参：`source_id` 必填且必须是已登记的 GitHub 源；`plugins` 为要发布的本地插件数组（至少一个），每项含 `plugin_id` 与可选的 `workspace_id`（仅工作区私有插件需要）。
  - 返回：`{ source_id, source_title, release_tag, release_title, packages, staging_dir }`；每个 `package` 含 `workspace_id`、`plugin_id`、`plugin_name`、`title`、`version`、`asset_name`、`asset_url`（默认预期下载地址）、`zip_path`、`zip_size` 与 `sha256`。
  - 行为：校验所有候选插件无阻塞问题且插件名不重复；单插件时 `release_tag` 为 `<插件名>-v<版本>`、`release_title` 为 `<标题> v<版本>`，多插件时使用时间戳批次 Tag 与标题；所有插件包共用同一个暂存目录 `~/.cogx_global/cache/publish/<source_id>/`，逐个按顶层 `<插件名>/` 打包 zip 并计算 sha256，目录内只保留 zip，不写入 `cogx-source.json`；重复生成先清空该源旧暂存目录再完全覆盖。
- `workshop.publish_check_asset({ url })`
  - 入参：`url` 必填，必须是 `https://` 完整地址。
  - 返回：`{ reachable: boolean }`。
  - 行为：向该地址发起只读首个字节的请求检测是否可访问；不下载整包、不修改本地文件。
- `workshop.publish_manifest({ source_id, packages })`
  - 入参：`source_id` 必填；`packages` 每项含 `plugin_id`、可选 `workspace_id` 与用户填写检测通过的 `asset_url`。
  - 返回：`{ source_json, entry_count }`。
  - 行为：校验 `asset_url` 为 https 完整地址，读取已生成的插件包文件重新计算 sha256，合并远程最新 `cogx-source.json` 并按最终下载地址生成清单文本；只返回结果，不在本地写入 `cogx-source.json`。
- `workshop.open_publish_dir({ source_id })`
  - 入参：`source_id` 必填。
  - 返回：`{ ok: true }`。
  - 行为：在系统文件管理器中打开该源共用的插件包暂存目录（目录内只有本次生成的 zip 包）；目录不存在返回 `NOT_FOUND`。
- `workshop.open_plugin_code_dir({ workspace_id?, plugin_id })`
  - 入参：`plugin_id` 必填；`workspace_id` 仅工作区私有插件需要，挂载源插件可省略；插件必须是本地工作区私有插件或挂载源插件。
  - 返回：`{ ok: true }`。
  - 行为：在系统文件管理器中打开该发布候选的源码目录，供用户手动修改 `#cogx-meta` 后重新读取；不会修改任何代码。
- `workshop.plugin_icon({ workspace_id?, plugin_id })`
  - 入参：同 `workshop.open_plugin_code_dir`。
  - 返回：`{ data_url: string | null }`；`data_url` 为图标 data URL，未声明、路径越界、格式不支持或不可读取时为 `null`。
  - 行为：按插件 `#cogx-meta.icon` 解析并校验图标文件（限制 512 KB 与常见图片格式），编码为 data URL 供发布页显示缩略图。
- `workshop.open_plugin_index({ workspace_id?, plugin_id })`
  - 入参：同 `workshop.open_plugin_code_dir`。
  - 返回：`{ ok: true }`。
  - 行为：校验候选插件的 `index.html` 存在后，调用系统「打开方式」对话框打开文件（Windows 使用 `SHOpenWithDialog`，其它平台回退系统默认程序），方便用户选择编辑器修改源码；不修改任何代码。
- `workshop.source_unregister({ source_id })`
  - 入参：`source_id` 必填，必须是已登记的 GitHub 源。
  - 返回：`{ removed: boolean }`。
  - 行为：取消登记该 GitHub 源，只删除本地登记记录 `~/.cogx_global/sources/github-<32hex>.json`；不触碰远程仓库、Release 与本地发布缓存；取消后从侧栏与发布源列表移除。
- `workshop.open_source_releases({ source_id })`
  - 入参：`source_id` 必填，必须是已登记的 GitHub 源。
  - 返回：`{ ok: true }`。
  - 行为：按来源记录的仓库地址拼出 `https://github.com/<owner>/<repo>/releases`，调用系统默认浏览器打开该页面。
- `workshop.open_source_repo({ source_id })`
  - 入参：`source_id` 必填，必须是已登记的 GitHub 源。
  - 返回：`{ ok: true }`。
  - 行为：按来源记录的仓库地址拼出 `https://github.com/<owner>/<repo>`，调用系统默认浏览器打开仓库主页。
- `workshop.install_plugin({ workspace_id, source_id, plugin_name })`
  - 入参：`workspace_id`、`source_id`（必须是已登记的 GitHub 源）与 `plugin_name`（源清单条目 `id`）必填。
  - 返回：安装或更新后的 `PluginView`。
  - 行为：拉取源清单找到对应插件条目，下载 zip（相对地址按 `raw.githubusercontent.com/<repo>/HEAD/<path>` 解析），校验 sha256 后解压到全局插件源缓存 `~/.cogx_global/cache/plugin_sources/<source_id>/<plugin_name>/`。未安装时自动写入已添加、已启用的登记记录；已安装时按更新处理：校验新版本不低于当前版本，先终止运行实例并把旧代码快照到工作区 `backups/plugins/<plugin_id>/`，替换目录后保留原有登记状态与插件数据、配置、授权。替换后重扫工作区运行时、推送插件变更与日志；条目不存在返回 `NOT_FOUND`，下载或校验失败返回对应错误。
- `workshop.uninstall_plugin({ workspace_id, source_id, plugin_name })`
  - 入参：同 `workshop.install_plugin`。
  - 返回：`{ removed: boolean }`。
  - 行为：终止该插件运行实例并清理壁纸槽位，删除全局源缓存代码目录与工作区登记记录，保留插件数据、配置与授权；之后插件在列表中回到未安装状态，可重新安装。
- `workshop.check_updates({ workspace_id })`
  - 入参：`workspace_id` 必填。
  - 返回：`{ items: WorkshopPluginUpdateView[], sources: WorkshopSourceRefreshView[] }`；`items` 每项含 `source_id`、`source_title`、`plugin_id`、`plugin_name`、`title`、`installed_version`、`latest_version`、`description` 与 `keywords`；`sources` 每项含来源标识、标题、是否成功与失败原因。
  - 行为：逐个拉取已登记 GitHub 源的远程 `cogx-source.json` 刷新本地快照，单个源失败不影响其他源；随后对比工作区已安装源插件的本地版本与快照条目版本（按 SemVer 比较），只返回远端版本更高的插件；不自动下载或更新。

### dialog

- `dialog.pick_directory({ title? })`
  - 入参：可选标题。
  - 返回：`{ path: string | null }`，用户取消返回 `null`。
  - 行为：打开系统原生目录选择器；无窗口层时返回 `NOT_SUPPORTED`。
- `dialog.pick_files({ title?, extensions? })`
  - 入参：可选标题与扩展名过滤列表。
  - 返回：`{ paths: string[] }`，取消返回空数组。
  - 行为：打开系统原生文件选择器；无窗口层时返回 `NOT_SUPPORTED`。
- `dialog.alert({ title?, message, level? })`
  - 入参：`message` 必填且非空；`title` 缺省 `CogX`；`level` 缺省 `info`。
  - 返回：`{ ok: true }`。
  - 行为：弹出系统原生消息框；无窗口层时返回 `NOT_SUPPORTED`。
- `dialog.resolve(params)`
  - 入参：按 `kind` 区分的标签联合（`DialogResolveParams`），返回统一为 `{ resolved: boolean }`。
  - 分支：
    - `{ kind: "notify", notification_id, action: "click" | "dismiss" }`：`click` 关闭通知窗口，插件仍在运行时聚焦插件并推送 `notify-click` 携带保存的 `data`；`dismiss` 移除记录并关闭窗口；返回 `{ resolved: true }`。
    - `{ kind: "confirm", request_id, confirmed }`：命中挂起确认请求时向等待中的插件请求返回结果并关闭确认窗；已失效编号返回 `{ resolved: false }`。
    - `{ kind: "fault", fault_id, action: "restart" | "terminate" | "dismiss" }`：只处理仍挂起的故障编号；不存在返回 `{ resolved: false }`。
    - `{ kind: "auth_dismiss" }`：仅当调用方是独立授权弹窗自身时关闭该弹窗，其它窗口调用无副作用；固定返回 `{ resolved: true }`。
    - `{ kind: "auth_open_center", workspace_id, plugin_id }`：向控制中心推送 `view.settings_requested` 定位对应插件“权限与配额”面板并请求打开控制中心设置窗，调用方是独立授权弹窗时同时关闭该弹窗；固定返回 `{ resolved: true }`。
  - 独立授权弹窗可调整大小（最小宽度 360），支持编辑配额、网络出口域名与工作区文件列表（不含点开头项）；已授权列表每个文件或目录整行展示并带移除按钮；“全部”位于目录列表最上方且无边框分割，目录树全部展开、不使用内滚动区与边框包裹；“授权 read / 授权 write”位于工作区文件读写权限卡片右上角，底部“取消 / 保存授权”把组装后的完整 `AuthRecord` 经 `permission.save` 一次提交并关闭。

## 文件传输

两条入口产出同一种暂存会话：

- 页面内拖入（HTML5 拖放）或剪贴板文本拿不到本地路径，文件字节不经过 WS 请求信封，统一走宿主域 HTTP 上传端点；请求头携带宿主窗口令牌 `Authorization: Bearer <token>`，请求体为原始字节，响应为 JSON。
- 点击选择文件或文件夹走系统原生选择器（`dialog.pick_files` / `dialog.pick_directory`），把路径交给 `import.from_paths`，由 Rust 直接读盘创建暂存会话（不做 HTTP 上传）。
- 两条入口都只写全局暂存目录，不直接改工作区；后续由 `import.prepare` 与 `import.commit` 完成导入；zip 与目录候选同时支持插件与主题，单 HTML 与剪贴板文本在 commit 时通过 `overrides` 二次确认标题与插件目录名。

HTTP 端点：

- `POST /__plugin_api/import/upload?kind=<zip|html>&name=<文件名>` → `{ staging_id }`；上传单个 zip 或 HTML 文件，流式落盘，不设大小上限；zip 会话状态为 `uploaded`，HTML 会话状态为 `extracted`；请求中断标记 `interrupted` 并保留缓存。
- `POST /__plugin_api/import/begin?name=<目录名>` → `{ staging_id }`；建立一个目录导入会话。
- `PUT /__plugin_api/import/file?staging_id=<会话编号>&path=<相对路径>` → `{ ok: true, file_count, size_bytes }`；向目录会话写入单个文件，拒绝越界、保留项与非法编码路径。

TS 客户端统一封装在 `api.import` 命名空间下：

- `api.import.upload_file({ file, kind, options? })`：上传单个 zip 或 HTML；返回 `staging_id`。
- `api.import.upload_directory({ name, files, options? })`：建立目录上传会话并依次上传 `files` 中每个 `{ path, file }`（内部按总字节聚合进度）；返回 `staging_id`。
- `options` 支持 `onProgress({ loaded, total })`、`signal`（`AbortSignal`）与 `messages`（本地化上传错误文案，缺省英文兜底）；传输错误统一抛 `HostApiError`，网络或中止为 `DISCONNECTED`，响应非法与缺失编号为 `INTERNAL`。

单文件与剪贴板导入统一由 Rust 主导解析与落盘，前端只负责把原始内容送入缓存并在 prepare 后让用户敲定名字：

1. 导入面板精简为拖入区域（`.zip` / `.html` / 文件夹）与并排四个按钮「压缩包」「文件夹」「HTML」「读取剪贴板」；前三个按钮走系统原生选择器再把路径交给 `import.from_paths`，拖拽上传走 HTTP 上传端点；「读取剪贴板」调用 `import.from_clipboard`，返回的 `paths` 交给 `import.from_paths`，只有 `text` 时作为原始 HTML 经 `api.import.upload_file` 上传；prepare 后展示候选插件卡片，点击卡片上的“复制到工作区 .cogx/plugins”无弹窗直接 `import.commit` 写入 `.cogx/plugins`。
2. 剪贴板读取全部由 Rust 完成（Windows 经 PowerShell 读取文件列表与文本，macOS 读取文本），不提供 textarea，也不在 JS 解析 HTML 或 JSONC。
3. `import.prepare` 由 Rust 解析单 HTML 的默认标题与预清洗插件名并返回候选；UI 只展示候选，并允许用户编辑最终标题与插件目录名。
4. 用户点击导入后，UI 调用 `import.commit` 并带上单 HTML 的 `overrides`；Rust 负责校验标题与目录名、按规则清洗去重、把最终标题写回 HTML 的 `#cogx-meta.title` 与 `<title>`，再原子移动到 `.cogx/plugins/<pluginName>/index.html`。
5. zip 与目录导入不提供二次改名，沿用原候选名清洗与重名追号逻辑；其中插件落盘 `.cogx/plugins/<plugin-name>/`，主题落盘 `.cogx/themes/<theme-name>/`；插件导入暂不支持 UI、CogX 合集与工作区模板。

插件图标、插件说明书、主题说明书与 UI 说明书属于资源内容，分别从 `plugin.get`、`theme.get`、`ui.get` 读取，不走文件传输接口。

## 推送事件

事件主要携带最小变更标识，前端收到后重新拉取受影响资源；主题样式链接由 `theme.links_changed` 直接推送地址数组，宿主不推送拼装好的业务视图快照。事件名清单由 Rust `crates/core/src/contract/events.rs` 生成到 `frontend/shared/types/events.ts`。

- `language.changed`：界面语言变化，全部宿主窗口接收。
- `workspace.changed`：工作区登记或打开状态变化，`data` 为 `{ workspace_id? }`；按 `workspace_id` 投递给控制中心与对应工作区窗口。
- `plugin.changed`：插件清单、偏好或运行状态变化，`data` 为 `{ workspace_id }`；按 `workspace_id` 投递给控制中心与对应工作区窗口。
- `permission.changed`：插件授权变化，`data` 为 `{ workspace_id, plugin_id }`；按 `workspace_id` 投递。
- `preset.changed`：分屏预设变化，`data` 为 `{ workspace_id }`；按 `workspace_id` 投递。
- `dock.changed`：插件坞配置变化，`data` 为 `{ workspace_id }`；按 `workspace_id` 投递。
- `view.focus_preset`：聚焦某个嵌入主窗的预设视图，`data` 为 `{ workspace_id, preset_id }`；按 `workspace_id` 投递，仅嵌入式预设会触发。
- `tab.changed`：工作区标签页快照变化，`data` 为 `{ workspace_id, tabs: WorkspaceTabView[], active_tab_id }`；由 Rust 在工作区标签打开/关闭/激活时推送，工作区标签页模块按 `workspace_id` 过滤后直接替换本地标签状态，不再由前端自行维护标签列表。
- `theme.changed`：主题选择变化，`data` 为 `{ workspace_id, theme }`；按 `workspace_id` 投递给控制中心与对应工作区窗口，供需要按主题刷新数据的页面使用。
- `theme.links_changed`：Rust 主动推送的宿主窗口主题样式链接，`data` 为 `{ links: string[] }`；按窗口类型与所属工作区分别投递：控制中心使用 Rust 维护的主题上下文（`view.open_control_settings` 会先把上下文切到目标工作区，控制中心初始 HTML 与推送都按该上下文取主题，`view.theme_context` 即使上下文未变也会补推一次），其它窗口使用自身工作区；前端只替换 `link[name="cogx-theme"]`，不刷新页面。
- `shortcut.changed`：快捷键绑定或冲突状态变化，`data` 为完整 `ShortcutListResult`（与 `shortcut.list()` 返回一致）；全部宿主窗口接收，工作区主窗据此替换本地应用内绑定表，快捷键管理页据此刷新列表。
- `developer_mode.changed`：开发者模式开关变化，`data` 为 `{ enabled }`；全部宿主窗口接收，用于显示或隐藏开发者工具栏。
- `import.progress`：导入进度，`data` 为 `{ staging_id, phase, current, total }`；`phase` 取值 `copying`（目录复制，按文件数）、`extracting`（解压，按字节）、`importing`（导入，按候选资源数）；由导入相关页面监听处理。
- `view.settings_requested`：控制中心设置面板定位请求，`data` 为 `{ workspace_id, plugin_id, preset_id, panel }`；由控制中心 `store` 在启动时直接订阅处理：`panel = "workshop-home"` 时切到 CogX 工坊首页；否则按跳转表切到目标工作区并打开对应设置页，带 `plugin_id` 时切到插件管理页并在列表刷新后打开该插件的独立详情窗口，带 `preset_id` 时打开分屏预设页并高亮定位，避免页面尚未挂载时丢失早期推送。
- `plugin.rate_limited`：插件调用超限提示，由控制中心页面监听处理。
- 广播按 `data.workspace_id` 过滤：控制中心与弹窗接收全部事件，工作区类窗口只接收本工作区事件；弹窗只处理 `language.changed`，其余事件忽略。
- TS 侧统一用 `client.on(event, handler)`（`onPush` 为等价别名）按事件名订阅推送并返回取消订阅函数；同一事件可注册多个处理器，载荷类型由 `HostPushMap` 收窄。数据仓库、语言模块、开发者工具栏与页面各自订阅所需事件，不再设共享事件中心。运行期按生成的 `HOST_PUSH_EVENTS` 白名单过滤未知事件；某个处理器抛错只记录日志，不影响同事件的其他处理器。
- TS 侧用 `client.onOpen(handler)` 订阅 WS 建立或重连成功事件，用于重新拉取资源；`client.dispose()` 停止重连并关闭连接。

## 前端组合职责

以下内容明确由前端根据原始资源计算，Rust 不再返回对应的派生字段或代做展示排序：

- 插件有效状态：`added`、`enabled`（内置默认启用，普通插件需已添加到工作区且启用）、`auto_reload`、`navbar`（用户覆盖 > Weblet 默认开启 > `meta.navbar`）、`default_mode`（Weblet 固定 `solo`，其余按登记覆盖 > 元数据默认 > `dock`；`wallpaper` 只是临时运行模式，不写入默认形态）。
- 插件派生展示：`configurable`（`meta.config` 非空）、`authorized_network` 与 `authorized_workspace`（由授权记录组合）、`running` / `running_mode` / `running_preset_id` / `state`（与运行实例列表按 `plugin_id` 关联）、代码与数据占用（从 `data.report` 关联）。
- 工作区派生展示：插件数量与插件标题列表（按需调用 `plugin.list` 后统计）、当前主题与主题时间表（读取 `workspace.preferences`）。
- 主题与 UI 派生展示：主题名、是否内置、是否可删除、当前启用 UI、主题与当前 UI 的兼容性（`ui` 含 `*` 或当前 UI 标识）与兼容性筛选。
- 说明书展示：Markdown 渲染与 HTML 清洗统一在前端完成，Rust 只返回原始文本。
- 图标兜底：无图标时由前端按插件标识哈希生成兜底色与首字图标。
- 列表排序、筛选、搜索与分页展示：全部集合 `list`（`workspace.list`、`plugin.list`、`instance.list`、`preset.list`、`permission.list`、`theme.list`、`ui.list`、`source.list`、`data.residuals`、`log.list`、`backup.list`、`cache.list`、`trash.list`）的搜索、筛选、排序与分页均由 Rust 完成，响应附带 `page` / `page_size` / `total` / `has_more`，前端只按页追加展示；`data.report` 的占用合计仍由前端累加。
- 时间表编辑：前端只编辑并提交 `ThemeScheduleConfig`，不启动本地计时器，不写本地存储；读取时间表直接取 `settings.get` 或工作区 `preferences`。
- 插件导入候选展示：导入面板按候选类型展示插件与主题，主题展示 `title` 与预清洗名；模块结果同时展示 `plugins` 与 `themes`；导入历史与再次导入结果由 UI 合并插件名与主题名展示。
- 剪贴板导入与单 HTML 命名：UI 只把 Rust 返回的剪贴板路径或文本送入暂存，并在 prepare 后展示/编辑标题与插件目录名；HTML 元数据解析、标题写回、命名清洗、重名追号与落盘全部在 Rust。

## 契约类型

新契约在 `crates/core/src/contract/` 中定义并由 ts-rs 生成到 `frontend/shared/types`；Rust 字段与 TS 接口同名同义，不做二次转换。Host API 请求参数集中在 `crates/core/src/contract/host_api/params/`（workspace/data/plugin 在 `host_api/params.rs`，集合查询在 `params/lists.rs`，权限/备份/日志/缓存/设置/系统/源/回收站/预设/插件坞在 `params/resources.rs`，启动器在 `params/launcher.rs`，主题与 UI 在 `params/theme.rs`，壁纸在 `params/wallpaper.rs`，对话框与弹窗回调在 `params/dialog.rs`，窗口在 `params/window.rs`）；响应契约集中在 `host_api/results/`（`mod.rs` 与 `lists.rs`），单条资源响应直接返回资源本体，已有视图类型直接复用。`events.ts`、`host_events.ts`、`methods.ts` 与 `limits.ts` 由 Rust 契约生成，ui-api 与 plugin-api 直接引用；`host_events.ts` 同时提供 `HostEventMap` 与事件名清单。ui-api 不手写 wire 响应形状，也没有参数转换层：`routes.ts` 由 `HostEventMap` 与 `HOST_EVENT_NAMES` 推导两段式域路由类型与路由树（不再维护手写路由表与兼容别名），`host.ts` 递归装配方法，`client.ts` 提供类型化 `emit` / `on`，`import-upload.ts` 封装导入 HTTP 上传；不再有 `api/*.ts` 包装层、`host-method-map.ts` 与 `host-types.ts`。

- 通用响应：`OkResult`、`RemovedResult`、`ResolvedResult`、`AutostartResult`、`SystemProxyResult`、`CacheCleanResult`、`DataCleanupResult`、`DataClearSiteDataResult`、`WindowStateResult`、`WorkspaceCollectionResult`（`items`）、`PluginWindowResult`（`state` + `instance`）、`BackupDeleteResult`、`BackupRestoreResult`、`TrashEmptyResult`、`WorkspacePathCheckResult`、`LogFilterOptionsResult`、`PermissionEntriesResult`、`ImportPrepareResult`、`ImportCommitResult`、`ImportFromPathsResult`、`ImportClipboardResult`、`DialogPickDirectoryResult`、`DialogPickFilesResult`、`HelperDocsResult`、`HelperCopyResult`、`HelperDocView`、`ShortcutBinding`、`ShortcutEventView`、`ShortcutConflictView`、`ShortcutListResult`。
- 列表响应：`WorkspaceListResult`、`DataResidualsResult`、`PluginListResult`、`PluginInstanceListResult`、`BackupListResult`、`PresetListResult`、`PermissionListResult`、`MountSourceListResult`、`ThemeListResult`、`UiListResult`、`LauncherListResult`、`WallpaperListResult`、`WorkspaceFileListResult`、`WorkspaceFileSearchResult`、`WorkspaceTabsResult`、`LogQueryResult`、`TrashListView`、`CacheListView`；统一以 `items` 承载当前页数组，分页元数据与域内元数据作为同级字段。
- 单条资源响应：`WorkspaceView`、`PluginView`、`PluginConfig`、`PresetView`、`ThemeView`、`ThemeScheduleConfig`、`MountSourceView`、`AuthRecord`、`TrashEntryView`、`LauncherView`、`RunningPluginView`、`DockConfig`、`GlobalSettings`、`WorkspaceDataView` 直接返回本体；`PluginDetailView`、`ThemeDetailView`、`UiDetailView` 保留资源加 `readme` 的详情结构。
- 复用视图：`PluginDetailView`、`ThemeDetailView`、`UiDetailView`、`TrashListView`、`LogQueryResult`、`LogExportResult`、`LogCleanupResult`、`CacheListView`、`BackupCleanupResult`。
- 工作区：`WorkspaceView`（登记记录、运行时状态与 `preferences`）、`WorkspacePreferences`、`FileOpenPreferences`（`default_launchers` 通用打开方式、`directory_launchers` 目录打开方式与 `rules`）、`FileOpenRule`（`extension`、`fixed`、`preview`、`launchers`；固定预览后缀由后端规范化并带 `fixed` 标记）、`WorkspaceCreateParams`、`WorkspaceUpdateParams`、`WorkspacePathParams`、`WorkspaceIdParams`、`WorkspaceReorderParams`、`WorkspaceFileEntry`、`WorkspaceFileListResult`、`WorkspaceFilePreviewResult`、`WorkspaceFilePreviewKind`（`text` / `image` / `html` / `audio` / `video` / `unsupported`）、`WorkspaceFileListParams`、`WorkspaceFileReadParams`、`WorkspaceFileSearchParams`、`WorkspaceFileSearchResult`、`WorkspaceFileOpenParams`、`WorkspaceFileOpenWithParams`、`WorkspaceTabView`、`WorkspaceTabKind`、`WorkspaceTabsResult`、`WorkspaceTabTargetParams`、`WorkspaceTabsReorderParams`、`WorkspaceTabsCloseAllParams`。
- 启动与详情：`StartupPreferences`、`StartupEntry`、`StartupTarget`、`StartupTargetKind`、`DetailKind`、`DetailOpenParams`。
- 启动器：`LauncherView`、`LauncherSource`、`LauncherKind`、`LauncherAddParams`、`LauncherUpdateParams`、`LauncherIdParams`、`LauncherLaunchParams`、`LauncherListResult`、`LauncherCacheView`。
- 插件坞：`DockConfig`（含 `detached`、`edge`、`items`、`hidden`、`transparent`、`titlebar`、`categories`、`category_order`、`assignments`）、`DockItem`、`DockItemKind`（`plugin` / `preset` / `launcher`）、`DockCategory`、`DockItemCategory`、`DockSaveParams`。
- 插件：`PluginView`、`PluginDetailView`、`PluginEntry`、`PluginMeta`、`PluginUpdateParams`、`PluginRunParams`、`PluginRestartParams`、`PluginScopedParams`、`PluginConfigSaveParams`、`PluginCloneParams`、`PluginInstanceListParams`、`PluginInstanceListResult`、`PluginWindowResult`、`PluginWindowUpdateParams`、`PluginWindowDevtoolsParams`、`ImportPrepareParams`、`ImportCommitParams`、`ImportStagingOverride`、`ImportCandidateView`、`ImportResourceKind`、`ImportOutcomeView`、`ImportedPluginView`、`ImportedThemeView`、`ImportFromPathsParams`、`ImportPathOutcomeView`。
- 权限与数据：`PermissionRecordView`、`PermissionSaveParams`、`PermissionPathParams`、`PermissionEntriesResult`、`PluginUsageView`、`WorkspaceDataView`、`ResidualReportView`。
- 外观：`ThemeView`、`ThemeDetailView`、`ThemeScheduleConfig`、`ThemeScheduleRule`、`ThemeSelectParams`、`ThemeDetailParams`、`ThemeContextUpdateParams`、`ThemeCloneParams`、`ThemeDeleteParams`、`ThemeScheduleSaveParams`、`UiView`、`UiDetailView`、`UiDetailParams`、`UiSelectParams`、`ControlSettingsOpenParams`。
- 其他资源：`RunningPluginView`、`PresetView`、`PresetInput`、`PresetSaveParams`、`PresetTargetParams`、`PresetRunParams`、`PresetSlotParams`、`DockConfig`、`DockSaveParams`、`BackupView`、`BackupKind`、`BackupListParams`、`BackupCleanupResult`、`ThemeBackupResidualView`、`ThemePreviewView`、`TrashEntryView`、`TrashListParams`、`TrashListView`、`LogEntryView`、`LogFilter`、`LogDirTarget`、`LogListParams`、`LogExportParams`、`LogCleanupParams`、`LogOpenDirParams`、`LogQueryResult`、`LogExportResult`、`LogCleanupResult`、`CacheListParams`、`CacheListView`、`CacheCleanResult`、`GlobalSettings`、`SettingsUpdateParams`、`MountSourceView`、`SourceListParams`、`SourceRegisterParams`、`SourceRenameParams`、`SourceIdParams`、`WallpaperSlotView`、`WallpaperListParams`、`WallpaperUpdateParams`、`WallpaperDisplayParams`、`ImportSessionView`、`ImportHistoryPluginView`、`ImportHistoryThemeView`、`UiLanguage`、`DialogResolveParams`、`WindowDevtoolsOpenParams`。

## 名词与概念

- **宿主域**：`cogx.localhost`，承载控制中心、工作区、Dock、预设与弹窗等宿主页面。
- **宿主 UI 权限**：宿主域内全部 UI 窗口共用同一套 `ui-api` 与同一份方法权限；插件令牌不能调用 `ui-api`，UI 层也不调用 `plugin-api`。
- **事件表**：`crates/core/src/contract/host_api/events.rs` 的 `HOST_EVENTS` 集中声明全部宿主事件（名称、`surface`、摘要），`HostRequest` 带标签枚举是事件名的唯一写法；分发层对枚举穷尽 `match`；typegen 导出的 `frontend/shared/types/host_events.ts` 约束 `ui-api` 的事件名参数；`routes.ts` 直接从 `HOST_EVENT_NAMES` 推导路由树，`ui-api` 的 `coverage.test.ts` 校验展开后的事件名集合与清单一致且均为两段命名。
- **资源接口**：按资源组织的方法集合，统一使用 `list` / `get` / `update` / `save` / `select` / `create` / `delete` 与明确动作动词，列表响应以 `items` 承载当前页，单条响应返回资源本体而非页面视图。
- **前端组合**：前端从多个原始资源接口拉取数据并在视图层合并派生状态、排序、筛选与合计，Rust 不计算展示字段。
- **重计算接口**：磁盘占用、内存采样、日志分页、缓存扫描等成本较高的读取接口，由 Rust 执行、前端按需调用。
- **文件传输**：宿主域 HTTP 上传端点，承载导入文件的原始字节，TS 客户端封装在 `api.import` 下。
- **插件导入**：把 zip、文件夹或单个 HTML 读入全局暂存会话，再由 prepare/commit 导入当前工作区的插件与主题；仅支持插件与主题，不支持 UI、CogX 合集与工作区模板。
- **剪贴板导入**：Rust 读取系统剪贴板返回路径与文本；路径走 `import.from_paths`，文本作为原始 HTML 上传到缓存，由 Rust prepare 解析标题与候选；用户在 UI 敲定标题与目录名后，通过 commit 的 overrides 交给 Rust 完成校验、标题写回与落盘。
- **工作区窗口**：`workspace.html`、`dock.html`、`presets.html`、`file.html`、`detail.html` 的独立窗口令牌；权限与其它宿主窗口等效，仅按工作区归属过滤广播。
- **窗口壳与标题栏**：宿主窗口与弹窗页面最外层的自绘容器与标题栏（两栏外壳 `HostShell`/`ShellTabs`、自绘标题栏 `WindowTitleBar`、共用窗口按钮 `WindowControlButtons`）；控制中心标题栏右侧以标签形态展示全域入口（齿轮图标 + 全局管理、镰刀锤子图标 + 插件工坊、带扳手图标的各工作区名称），标签宽度在 152px 至 108px 间自适应、放不下时末尾显示正方形溢出按钮并 hover 展开全部标签下拉框；工作区主窗左上角显示工作区名，标签保留关闭按钮，控制中心标签无关闭按钮；控制中心与工作区主窗最小尺寸为 360×280；Windows 画圆角主题色边框并把窗口按钮靠右对齐，macOS 保留原生红绿灯（Overlay），弹窗只保留关闭按钮且全平台不透明。
- **详情窗口与文件预览窗口**：`detail.html` 承载插件详情、分屏预设编辑与主题/UI 说明书，`file.html` 承载独立文件只读预览；两者按工作区归属跟随主题、最小宽度 360、始终显示在系统任务栏；同一目标只保留一个窗口，重复打开仅聚焦。
- **契约类型**：`contract/` 里带 `#[derive(TS)]` 的请求参数与资源结构，以及生成的 `events.ts` / `limits.ts` 常量，由 typegen 生成到 `frontend/shared/types`。
