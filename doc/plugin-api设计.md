# plugin-api 设计

**受众**：插件 API 维护者、Rust 分发层维护者，以及编写 TypeScript 或 JavaScript 插件的开发者。

**范围**：`window.cogx` 的对外形态、类型生成方式、参数校验归属、事件命名收紧与 wire 协议约定。

**目的**：在保持插件作者熟悉的函数式外观不变的前提下，把 plugin-api 的结构收紧到与 ui-api 同一套规则：单一真相在 Rust、类型与常量全部生成、运行时校验只存在一处；同时让 TypeScript 插件作者能在编译期发现事件名与参数错误。当前尚未实现，落地时同步改写《4.1.API详细设计》《2.插件规范》与 `assets/doc/plugin-api.md`。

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
- **`cogx.on` 的事件名类型化**：内置宿主事件（`visibility-change`、`config-change`、`instance-change`、`notify-click`）在 `cogx.d.ts` 中给出载荷类型与事件名联合类型，写错事件名 TypeScript 直接报错；自定义事件仍接受 `string`，由重载签名区分。
- **`cogx.meta` 类型收紧**：由 `CogxMeta` 固定字段类型，`permissions`、`solo`、`weblet`、`config` 的结构不再手写。

---

# 实现结构

## 类型与常量生成

```text
crates/core/src/contract/plugin_api/   # 唯一真相：各方法入参/出参类型、PLUGIN_METHODS、宿主事件名、错误码、限额常量
        │  typegen（bun run precompile 阶段）
        ▼
frontend/plugin-api/public-types.ts    # 生成的公开类型（原手写文件删除）
frontend/plugin-api/cogx.d.ts          # 由公开类型 + 宿主事件映射生成，供插件 tsconfig 引用
frontend/shared/types/plugin_events.ts # 生成的 PLUGIN_METHOD_NAMES 与 CogxHostEventMap
```

- `public-types.ts` 不再手写，只由生成器产出；需要补充说明的文字以 Rust 类型的文档注释为准（`ts-rs` 会带出注释）。
- `cogx.d.ts` 与 `public-types.ts` 加入 `.gitignore` 的生成物清单，`bun run check` 重新生成后与已有产物比对，存在漂移直接失败。
- `cogx.d.ts` 同时给出 `ERROR_CODES` 与限额常量的字面量类型，插件作者在编辑器里即可看到合法取值。

## 参数校验归属

| 层                                        | 职责                                                                                                                           |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| Rust 分发层                               | 唯一校验者：事件名、参数字段类型与取值范围、权限、路径安全、配额、限流、审计                                                   |
| `frontend/plugin-api`                     | 只做传输适配：把 `ArrayBuffer` 转为二进制载荷、把不可序列化值（函数、`Symbol`、循环引用）在发出去之前拦截为 `INVALID_ARGUMENT` |
| `frontend/plugin-api/src/api/validate.ts` | 删除各域重复的字段规则校验，只保留上述"可序列化性"守卫，防止明显错误发出无意义的帧                                             |

这样字段规则只在 Rust 写一次；错误码与错误消息由 Rust 统一返回，插件侧不再出现两套校验结论不一致的情况。

## 分发与登记

- `PLUGIN_METHODS` 仍是插件可调用面的唯一清单；每个方法登记名称、是否内部握手、是否写审计、是否允许二进制载荷、所需权限、限流规格与摘要。
- `frontend/plugin-api` 的 facade 方法名与 `PLUGIN_METHODS` 的对应关系放进生成的 `PLUGIN_METHOD_NAMES`，`bun run check` 断言"facade 暴露的方法集合 = PLUGIN_METHODS 去掉 internal"。
- 宿主事件名由 Rust `CogxHostEventMap` 导出，TS 侧 `cogx.on` 的重载类型、`plugin-api.md` 的事件列表都从它来。

---

# wire 协议

- 请求头：`{ "id", "token", "event": "storage.read", "data": { … } }`。
- 响应头：`{ "id", "ok": true, "data": … }` 或 `{ "id", "ok": false, "error": { "code", "message" } }`。
- 推送头：`{ "event": "<事件名>", "sender": "<pluginId 或 CogX>", "data": …, "binary": false }`。
- 与 ui-api 的唯一差别是令牌：一般插件持注入脚本闭包里的实例令牌，Weblet 不携带令牌、由宿主按 WebView 标签识别；`internal.*` 保留为握手与内部管道的保留方法名，不写审计、不对插件文档开放。

---

# 验收与防漂移

- 生成物漂移检查：`cogx.d.ts`、`public-types.ts`、`plugin_events.ts` 与 Rust 重新生成的结果逐字节一致。
- 方法集合覆盖测试：facade 暴露的每个方法都能在 `PLUGIN_METHODS` 找到，反之除 `internal.*` 外每个方法都有 facade 入口。
- 事件名类型测试：`cogx.on({ event: "not-a-real-host-event" })` 在 `vue-tsc` / `tsc` 下必须报错。
- 运行时测试：未知事件、缺字段、字段类型错误的请求分别返回 `NOT_SUPPORTED` 与带字段路径的 `INVALID_ARGUMENT`。

---

# 名词与概念

- **plugin-api**：插件侧调用宿主的唯一接口层，对外即 `window.cogx`。
- **facade**：`window.cogx` 上暴露的函数式方法集合，是 wire 事件在插件侧的映射层。
- **wire 事件名**：请求头里的 `event` 字段，统一 `<域>.<动作>` 的 snake_case 写法。
- **宿主事件**：宿主推给插件的事件（`visibility-change`、`config-change`、`instance-change`、`notify-click`），`cogx.on` 可订阅，插件不能 `emit`。
