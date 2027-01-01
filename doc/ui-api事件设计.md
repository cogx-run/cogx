# ui-api 事件设计

**受众**：CogX 宿主前端维护者、Rust 分发层维护者，以及后续接入的 CLI、DeepLink 与 AI 调用方。

**范围**：ui-api 从"宿主方法表"改为"事件表"的设计约定、事件命名、信封格式、业务域与 UI 域划分与类型收紧方式。

**目的**：让 CogX 的所有能力都以事件表达——UI 通过事件操控 CogX，CLI、DeepLink 与 AI 也通过同一批事件在无 UI 的情况下完成同样的操作；同时借助 Rust 枚举与生成的 TypeScript 映射，把"拼错事件名只能运行时发现"的风险收回到编译期。本文已落地；事件目录、推送事件与逐事件说明以 `frontend/ui-api/src/ui-api.md` 为准，本文件只保留设计约定、响应约定与权限边界。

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
- 参数与响应字段统一 snake_case；错误码以 `crates/core/src/contract/error.rs` 的 `ErrorCode` 为准（十一个标准错误码与六个 `SHORTCUT_*` 宿主校验码）。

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

# 权限与边界

- 宿主窗口令牌可调用全部 `business` 与 `ui` 事件；插件令牌调用任一宿主事件均返回 `PERMISSION_DENIED`。
- 未来的 CLI、DeepLink 与 AI 调用方使用独立身份令牌，只允许 `business` 事件；调用 `ui` 事件返回 `NOT_SUPPORTED`。
- `surface` 只写在 Rust 的 `HOST_EVENTS` 表里，生成物同步到 `UI_EVENT_NAMES`；不按窗口类型再区分权限。

---

# 名词与概念

- **事件**：一次带名字的调用或一次带名字的推送；请求事件写成 `<域>.<动作>`。
- **surface**：事件的调用面标记，`business` 为产品能力，`ui` 为宿主窗口专属动作。
- **HostRequest**：Rust 侧带标签的事件请求枚举，事件名的唯一写法。
- **HostEventMap**：由事件表生成的 TS 映射，约束 `emit` 的事件名、入参与返回值。
- **命名空间薄封装**：生成在 `client.emit` 之上的 `client.api.<域>.<动作>` 函数，供 UI 代码以函数调用方式使用。
