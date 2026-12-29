# AGENTS.md

## 技术基准

- rustc >= 1.101
- Tauri >= v2.13
- bun >= 1.5
- Vue >= 3.5
- TypeScript >= 6.0
- Tailwind CSS >= 4.3
- shadcn-vue >= 2.9

其余依赖和版本遵循 `./package.json` 和 `./Cargo.toml`。

## 核心哲学

- 实用优先，直白平铺，一眼看懂归属，零心智负担。
- 文本风格 通俗、客观、精炼。(适用于注释、对话、文档)

## 执行规范

- 我的输入如果存在事实或逻辑错误，优先指出。
- 遇到信息缺失或有歧义时，立即暂停并直接追问。
- 存在更好更优的方案一定要即时提出来。
- 任何文件改动前，先罗列改动清单与摘要，明确收到“开始执行”后方可动工。
- 每次改动前先执行一遍【交付验证协议】，确认基线通过后再修改代码。
- 关键的函数、定义、方法、单元测试要有注释。
- 一个文件做好一件事：按“业务闭环”内聚，职责变大就拆模块；公共方法与常量抽到共享模块，不重复实现，单文件不超过 500 行。（.vue 单文件不受行数限制）

## 项目工程结构

Cargo 与 bun 的双工作区。

```text
cogx/
├── Cargo.toml                       # Rust 工作区清单
├── package.json                     # bun 工作区清单，workspaces 指向 frontend/*
├── script                           # 工程辅助脚本，js 编写，bun 执行
├── doc/                             # 文档与说明
├── assets/                          # 随包资源：内置插件、内置主题、内置 UI、图标、构建产物
│   └── doc/                         # AI 助手内置文档：helper.md、cogx.md、plugin-api.md、theme.md
├── crates/
│   ├── fs/                          # 文件层：FileStore 抽象与标准实现
│   └── core/                        # 核心层：规则、契约与运行时
│       └── src/
│           ├── contract/            # 契约类型与 Host API 方法表
│           └── runtime/             # CoreRuntime、端口与运行时服务（Tokio 保留在此）
├── src-tauri/                       # 宿主适配层
│   ├── tauri.conf.json              # 应用标识、窗口、构建与安全配置
│   └── src/
│       ├── platform/                # 平台能力层：OS 差异收口
│       ├── server/                  # Web 服务层：静态资源、WS/IPC、事件与注入投递
│       └── window/                  # 窗口层：Tauri 窗口与 WindowPort 实现
└── frontend/
    ├── plugin-api/                  # 注入脚本源码
    ├── shared/                      # 共享包 导入路径 @cogx/shared
    │   ├── types/                   # ts-rs 生成的共享 TS 类型，禁止手改，不纳入版本管理
    │   └── protocol/                # 手写共享协议层：二进制帧编解码与重连退避
    ├── ui-api/                      # UI层API封装
    └── ui-origin/                   # UI层，Vite 多页面项目
```

分层边界：

- Core 不依赖 Tauri、WebView、HTTP 或平台 FFI，不直接调用 `std::fs`，文件读写走 `cogx_fs`。
- 事件与注入由 Core 定义（`EventSink`、`HostEventSpec`、注入规则），Web 服务层负责编码、过滤与投递。
- 平台能力统一收口在 `src-tauri/src/platform`，后续平台 API 调用全部在该层实现；Core 通过 `ClockPort`、`MetricsPort`、`WindowPort` 等端口调用。

本项目为前后端分离架构，每次代码修改需要核对并修订 `frontend/ui-api/src/ui-api.md`。

AI 助手文档要求：

- 文档保持通俗、精简、流畅，概念和名词解释统一放到 `assets/doc/cogx.md`。
- 修改或新增功能、按钮名称或位置，同步修订`assets/doc/cogx.md`。
- 修改 plugin-api，同步修订 `assets/doc/plugin-api.md`。
- 修改主题定义或 CSS 变量规范时，同步修订 `assets/doc/theme.md`。
- 修改 AI 助手提示词规则、文档清单或写入路径约定时，同步修订 `assets/doc/helper.md`。

## Rust 规范

- 遵循官方标准命名法（类型 PascalCase，函数/变量 snake_case，常量大写）。
- 严禁在业务代码中手写生命周期（`'a`）；借用冲突一律使用所有权转移或显式 `.clone()`。
- 严禁使用 `.unwrap()` 和 `.expect()`，统一用 `?` 抛出错误，内部函数统一返回 `anyhow::Result<T>`。
- 业务逻辑像写 Go 一样平铺，优先卫语句提前 `return`，循环统一用 `for item in items`，严禁两层以上函数式链式调用。
- 严禁通配符导入（`use xxx::*`）；业务自定义结构体必须显式初始化全部字段。
- `CoreRuntime` 字段私有，统一用 `CoreRuntimeConfig` 构造，外部通过访问器读取。
- 单元测试遵循 Rust 官方惯例：常规模块内联 `#[cfg(test)] mod tests`；单测体量大的模块拆到同目录 `tests.rs` 子模块（`#[cfg(test)] mod tests;`）；跨模块黑盒集成测试放 crate 根 `tests/`，共享辅助放 `tests/common/mod.rs`。
- 不编写深层 Trait 继承与复杂泛型。

## Tauri & 跨端通信规范

- DTO 统一挂载 `#[derive(serde::Serialize, serde::Deserialize)]`。
- Command 必须为 `async fn`，返回值固定为 `Result<T, String>`，边界处使用 `.map_err(|e| e.to_string())` 转换错误。
- 全局状态由 `tauri::State` 托管，获取锁后必须在独立块作用域 `{ ... }` 内就地释放，严禁持锁 `.await`。
- 传输与业务分离：WebSocket / IPC 层只处理连接、收发与清理，帧解析后的消费端放在独立分发模块，业务函数不得依赖传输类型细节；新方法只扩展分发与业务模块。
- WS 统一走二进制帧：6 字节前缀（版本 u8、类型 u8、头长度 u32 大端）+ UTF-8 JSON 头 + 可选原始载荷；文本帧直接忽略并记警告，不关闭连接；原始载荷不做 base64/JSON/UTF-8 转换，JS 侧转换全部收口在 `window.cogx`。
- 本地 HTTP 与 WebSocket 服务除非进程结束否则不得停止；请求错误必须转成响应返回调用方并记录日志。

## JS / TS 规范

- 代码风格严格遵循 `./.oxlintrc.json`。
- 前后端通信、IPC 传参、DTO 与 JSON 字段强制统一使用 snake_case。
- 宿主 UI 的 TS 接口字段严格与 Rust 结构体同名，严禁做二次转换；`window.cogx` 是面向插件开发者的对外便捷对象，不受这条约束，字段可用 camelCase，映射只在 `frontend/plugin-api` 封装层做一次。
- 严禁在视图层/组件内裸写 `invoke` 或 `listen`，所有宿主 API 调用必须在`frontend/ui-api`下做强类型平铺封装。

## Vue 规范

- 本项目为 Tauri MPA 多窗口架构，一个 HTML 即一个独立页面，严禁引入 Router 与 Pinia。
- Vue 组件文件名与标签统一使用 PascalCase（如 `NavSidebar.vue`，`<NavSidebar />`）。
- 组件统一使用 `<script setup lang="ts">`。
- 响应式状态统一使用 `ref()`，严禁使用 `reactive()`。
- 计算属性与监听器逻辑一律平铺展开，禁用晦涩单行简写。
- 能用 shadcn-vue 现成组件就不要自己写：优先复用 `frontend/ui-origin/src/components/ui` 下已有组件；缺失时按 shadcn-vue 风格补齐。
- 页面根节点、功能区卡片与组件自定义类名统一使用 BEM 命名，并且全部以 `cogx-` 开头；类名必须放在 `class` 最前面（shadcn 组件优先用已提供的 `bem` / `block` 属性透传），不要把自定义类名混在 Tailwind 类名后面。
- 页面刷新与加载状态不得引起布局抖动：刷新时保留现有列表或内容的原有占位，不用会闪现又消失的“正在加载…”文案替换列表，按钮用 `loading` 状态反馈，按钮文案不随加载态换字。
- 修改已完成的功能、按钮文案或按钮位置时，按上文同步对应 `assets/doc/` 文档。

## 测试分级规范

- 简短私有逻辑 → 源码底部（`#[cfg(test)] mod tests`）；
- 复杂单测与大量 Mock → 同级单文件（`tests.rs` / `*.test.ts`）；
- 黑盒集成测试 → 根目录 `tests/`。

## 交付验证协议

改动完成后，按改动范围在终端完成对应验证，达到 0 Warning(s), 0 Error(s) 后方可交付：

```bash
# 改动 Rust 后执行：
bun run check:rust

# 改动前端或契约类型后执行：
bun run check
```

`bun run dev` 会先预编译（i18n、typegen、内置主题、plugin-api、ui-origin）并监听 ui-origin 源码增量重建（修改后手动刷新窗口）；`bun run precompile` 单独生成全部随包资源与前端产物，供 dev、check、f-update 与构建钩子复用；`bun run build` 执行 `tauri build`，构建前由 Tauri 钩子调用 `bun run precompile`；`bun run check` 是只读校验，依次执行内置主题校验、预编译、oxlint、oxfmt 检查、单测、类型检查与 Rust 检查（fmt / test / clippy），不自动改文件；需要自动修复时执行 `bun run fix`。所有生成物（`assets/i18n/`、`assets/plugin-api/`、`assets/themes/`、`assets/system/cogx-base.css`、`assets/ui/`、`frontend/plugin-api/cogx.d.ts`、`frontend/shared/types/`）均不纳入版本管理；契约类型定义在 `crates/core/src/contract/`，生成物位于 `frontend/shared/types/`，由 `frontend` 中的项目共用。
