# plugin-api 设计

**受众**：插件 API 维护者、Rust 分发层维护者，以及编写 TypeScript 或 JavaScript 插件的开发者。

**范围**：`window.cogx` 的对外形态、类型生成方式、参数校验归属、事件命名收紧与 wire 协议约定。

**目的**：在保持插件作者熟悉的函数式外观不变的前提下，把 plugin-api 的结构收紧到与 ui-api 同一套规则：单一真相在 Rust、类型与常量全部生成、运行时校验只存在一处；同时让 TypeScript 插件作者获得宿主事件的名称候选与载荷类型。本文已落地（见文末「落地记录」）。

---

# 总则

- **对外仍是 `window.cogx` 函数式 API**。插件作者继续写 `cogx.storage.read({ path })`、`cogx.on({ event, handler })`，不改成字符串事件调用；插件是外部代码，很多人不用 TypeScript，函数式外观认知成本最低。
- **插件不可信，运行时是唯一防线**。对 JS 作者不存在编译期检查，所以参数、权限、路径、配额、限流的校验全部收口在 Rust 分发层；TypeScript 作者额外获得由 Rust 生成的 `cogx.d.ts`，把能在编译期发现的错误前移。
- **单一真相在 Rust**：方法名、入参、出参、错误码、限额、宿主事件名只在 `crates/core/src/contract` 定义一次；`cogx.d.ts`、`public-types.ts` 里的签名、`window.cogx` 的方法清单都由它生成，禁止手写第二份。
- **wire 与 ui-api 同构**：插件与宿主的请求都走同一信封、同一种 `<域>.<动作>` 命名；宿主与 UI 走 WS，Weblet 走 Tauri IPC，差别只在传输与令牌方式。

---

# 对外形态

## 不变的部分

`window.cogx` 的命名空间、方法名与方法语义保持不变，已有文档《4.1.API详细设计》的调用契约继续有效：

- `cogx.instance`、`cogx.meta`、`cogx.config`：只读对象。
- `cogx.storage`：`read` / `write` / `list` / `delete` / `usage`。
- `cogx.workspace`：`read` / `write` / `list` / `delete`。
- `cogx.timer`：`every` / `after` / `at` / `clear`。
- `cogx.on` / `cogx.off` / `cogx.emit`。
- `cogx.plugin`：`run` / `exit`。
- `cogx.window`：`minimize` / `toggleMaximize` / `toggleFullscreen` / `close` / `getState`（仅一般插件 Solo 窗口）。
- `cogx.notify`、`cogx.confirm`、`cogx.openUrl`、`cogx.requestAuth`、`cogx.fetch`。

## 收紧的部分

- **wire 方法名统一 snake_case**：`openUrl` → `open_url`，`requestAuth` → `request_auth`；JS 外观仍保留 `cogx.openUrl()` 与 `cogx.requestAuth()`，camelCase 只存在于 `frontend/plugin-api` 的映射层。其余 wire 名（`storage.read`、`plugin.run`、`window.toggle_maximize` 等）已是 snake_case，保持不变。
- **`cogx.on` 的事件名类型化**：内置宿主事件（`visibility-change`、`config-change`、`instance-change`、`notify-click`）在 `cogx.d.ts` 中给出载荷类型与事件名联合类型，订阅时回调 `data` 按事件名收窄；自定义事件名继续接受任意 `string`，由重载签名区分。由于自定义事件是开放的命名空间，拼错的自定义事件名仍只在宿主运行时被拒绝，这是保留开放性的代价，已在《4.1.API详细设计》写明。
- **`cogx.meta` 类型收紧**：由 `CogxMeta` 固定字段类型，`permissions`、`solo`、`weblet`、`config` 的结构不再手写。

---

# 实现结构

## 类型与常量生成

```text
crates/core/src/contract/methods.rs        # 唯一真相：PLUGIN_METHODS（方法名、权限、限流、二进制载荷）
        │  export_bindings_methods（bun run precompile 阶段）
        ▼
frontend/shared/types/methods.ts           # 生成的 PLUGIN_METHODS / PLUGIN_PUBLIC_METHODS 常量与字面量类型

crates/core/src/contract/plugin_events.rs  # 唯一真相：宿主保留事件名与载荷结构
        │  export_bindings_plugin_events
        ▼
frontend/plugin-api/src/plugin-events.generated.d.ts  # 生成的宿主事件载荷与 PluginHostEventMap

frontend/plugin-api/src/public-types.ts    # 面向插件作者的公开类型入口（自包含，`cogx.d.ts` 的来源之一）
        │  buildPluginApi 合并
        ▼
frontend/plugin-api/cogx.d.ts              # 供插件 tsconfig 引用的完整声明
```

- `public-types.ts` 仍是面向插件作者的手写公开类型入口（保持函数式外观与 `window.cogx` 契约稳定）；宿主保留事件的名称与载荷类型由 `crates/core/src/contract/plugin_events.rs` 生成到 `plugin-events.generated.d.ts`，`buildPluginApi` 把两者合并进 `cogx.d.ts`。
- `cogx.d.ts` 与 `plugin-events.generated.d.ts` 在生成物清单中并由 `.gitignore` 忽略，`bun run precompile` 每次重新生成；`bun run check` 先执行预编译再跑类型检查。

## 参数校验归属

| 层                                        | 职责                                                                                                                           |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| Rust 分发层                               | 唯一校验者：事件名、参数字段类型与取值范围、权限、路径安全、配额、限流、审计                                                   |
| `frontend/plugin-api`                     | 只做传输适配：把 `ArrayBuffer` 转为二进制载荷、把不可序列化值（函数、`Symbol`、循环引用）在发出去之前拦截为 `INVALID_ARGUMENT` |
| `frontend/plugin-api/src/api/validate.ts` | 删除各域重复的字段规则校验，只保留本地结构守卫（回调必须是函数、本地订阅 id 为安全整数）与不可序列化内容拦截                   |

这样字段规则只在 Rust 写一次；错误码与错误消息由 Rust 统一返回，插件侧不再出现两套校验结论不一致的情况。

## 分发与登记

- `PLUGIN_METHODS` 仍是插件可调用面的唯一清单；每个方法登记名称、是否内部握手、是否写审计、是否允许二进制载荷、所需权限、限流规格与摘要。
- `PluginTransport` 的请求方法名参数收窄为生成的 `PluginMethod` 联合类型，facade 调用点写错 wire 方法名在 `tsc` 阶段报错；`PLUGIN_METHODS` 与分发表的覆盖由 `src-tauri` 集成测试遍历校验。
- 宿主事件名与载荷由 Rust `plugin_events.rs` 导出为 `PluginHostEventMap` 生成声明，TS 侧 `cogx.on` 的重载类型、`plugin-api.md` 的事件列表都以它为准。

---

# wire 协议

- 请求头：`{ "id", "token", "event": "storage.read", "data": { … } }`。
- 响应头：`{ "id", "ok": true, "data": … }` 或 `{ "id", "ok": false, "error": { "code", "message" } }`。
- 推送头：`{ "event": "<事件名>", "sender": "<pluginId 或 CogX>", "data": …, "binary": false }`。
- 与 ui-api 的唯一差别是令牌：一般插件持注入脚本闭包里的实例令牌，Weblet 不携带令牌、由宿主按 WebView 标签识别；`internal.*` 保留为握手与内部管道的保留方法名，不写审计、不对插件文档开放。

---

# 验收与防漂移

- 生成物一致性：`bun run precompile` 每次重新生成 `methods.ts`、`host_events.ts`、`plugin-events.generated.d.ts` 与 `cogx.d.ts`，`bun run check` 从 Rust 重新生成后再做类型检查。
- 方法集合覆盖：`PluginTransport` 的方法参数类型收窄为生成的 `PluginMethod` 联合类型，业务代码写错 wire 方法名在 `tsc` 阶段报错；`PLUGIN_METHODS` 与分发表的覆盖由 `src-tauri` 的集成测试遍历校验。
- 事件类型测试：`frontend/plugin-api/src/api/events.test.ts` 的「宿主事件类型」用例在 `tsc` 下验证 `visibility-change` 与 `config-change` 的回调 `data` 按事件名收窄。
- 运行时测试：未知事件、缺字段、字段类型错误的请求由 Rust 返回 `NOT_SUPPORTED` 与 `INVALID_ARGUMENT`，含义见《4.1.API详细设计》。

---

# 落地记录

- wire 方法名：`openUrl` → `open_url`、`requestAuth` → `request_auth`（Rust 方法表、限流键、分发、集成测试与插件侧调用点同步）；JS 外观不变。
- 宿主事件类型：`crates/core/src/contract/plugin_events.rs` 定义载荷结构体，推送侧直接序列化这些结构体；导出测试生成 `plugin-events.generated.d.ts`，由构建脚本并入 `cogx.d.ts`。
- 校验归属：删除插件侧各域的字段校验（路径、通知标题、网址、定时参数等），只保留本地结构守卫（回调必须是函数、本地订阅 id 为安全整数、不可序列化内容拦截）；字段规则与权限由 Rust 分发层判定。

---

# 名词与概念

- **plugin-api**：插件侧调用宿主的唯一接口层，对外即 `window.cogx`。
- **facade**：`window.cogx` 上暴露的函数式方法集合，是 wire 事件在插件侧的映射层。
- **wire 事件名**：请求头里的 `event` 字段，统一 `<域>.<动作>` 的 snake_case 写法。
- **宿主事件**：宿主推给插件的事件（`visibility-change`、`config-change`、`instance-change`、`notify-click`），`cogx.on` 可订阅，插件不能 `emit`。
