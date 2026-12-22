# AGENTS.md

## 技术基准

- rustc >= 1.100
- Tauri >= v2.13
- bun >= 1.5
- Vue >= 3.5
- TypeScript >= 6.0
- Tailwind CSS >= 4.3
- shadcn-vue >= 2.9 (当前阶段不引入)

详细依赖版本详见 `package.json` 和 `Cargo.toml`。

## 核心哲学

- 实用优先，直白平铺，一眼看懂归属，零心智负担。
- 文本风格 通俗、客观、精炼。(适用于注释、对话、文档)

## 执行规范

- 遇到信息缺失或有歧义时，立即暂停并直接追问。
- 我的输入如果存在事实或逻辑错误，优先指出。
- 任何文件改动前，先罗列改动清单与摘要，明确收到“开始执行”后方可动工。
- 每次改动前先执行一遍【交付验证协议】，确认基线通过后再修改代码。
- 关键的函数、定义、方法、单元测试要有注释。
- 一个文件做好一件事：按“业务闭环”内聚，职责变大就拆模块；公共方法与常量抽到共享模块，不重复实现，单文件不超过 500 行。

## 项目工程结构

Cargo 与 bun 的双工作区。

```text
cogx/
├── Cargo.toml                       # Rust 工作区清单
├── package.json                     # bun 工作区清单，workspaces 指向 frontend/*
├── script                           # 工程辅助脚本，js 编写，bun 执行
├── doc/                             # 迁移与实现说明
├── crates/
│   ├── fs/                          # 文件层：FileStore 抽象与标准实现
│   └── core/                        # 核心层：规则、契约与运行时，不依赖 Tauri、WebView、HTTP、平台 FFI
│       └── src/
│           ├── contract/            # 契约类型与 Host API 方法表
│           └── runtime/             # CoreRuntime、端口与运行时服务（Tokio 保留在此）
├── src-tauri/                       # 宿主适配层
│   ├── tauri.conf.json              # 应用标识、窗口、构建与安全配置
│   └── src/
│       ├── platform/                # 平台能力层：OS 差异唯一收口（时钟/指标/自启/编辑器/打开器/选择器/提示）
│       ├── server/                  # Web 服务层：静态资源、WS/IPC、事件与注入投递
│       └── window/                  # 窗口层：Tauri 窗口与 WindowPort 实现
└── frontend/
    ├── cogx-api/                    # 注入脚本，TypeScript 写，零依赖
    │   └── dist/
    │       ├── cogx-http.min.js
    │       └── cogx-ipc.min.js
    ├── shared/
    │   ├── types/                   # ts-rs 生成的共享 TS 类型，禁止手改，不纳入版本管理
    │   └── protocol/                # 手写共享协议层：二进制帧编解码与重连退避
    ├── host-api/                    # 独立宿主 API 客户端项目，导入路径 @host-api，包名 host-api
    └── views/                       # Vite 多页面项目，一个 HTML 一类窗口
```

分层边界：

- Core 不依赖 Tauri、WebView、HTTP 或平台 FFI，不直接调用 `std::fs`，文件读写走 `cogx_fs`。
- 事件与注入由 Core 定义（`EventSink`、`HostEventSpec`、注入规则），Web 服务层负责编码、过滤与投递。
- 平台能力统一收口在 `src-tauri/src/platform`（平台能力层），Core 通过 `ClockPort`、`MetricsPort`、`WindowPort` 等端口调用；强制规则见下方「平台层规范」。

本项目为前后端分离结构，前后端通信走 Api，每次代码修改需要核对并修订一下 Api 文档：

- frontend/cogx-api/cogx-api.md
- frontend/host-api/src/host-api.md

## 平台层规范

- 平台能力层只有一个位置：`src-tauri/src/platform/`。后续一切平台 API 调用与操作系统差异，全部在这一层实现；`host`、`server`、`window`、`tray` 等业务模块只调用平台层暴露的平铺函数与端口实现，不直接写平台分支与系统调用。
- 必须收口的内容：`#[cfg(target_os = ...)]`、`cfg!(target_os = ...)` 等平台分支；`std::process::Command` 调系统命令；注册表与系统设置读写；开机自启；系统文件管理器、外链与外部编辑器打开；原生文件选择器与消息框；系统通知与全局快捷键；平台连续时钟与进程内存指标。
- Core 不反向依赖平台层。Core 只定义 `ClockPort`、`MetricsPort`、`WindowPort`、`EventSink` 等端口；桌面端实现放在 `platform/`（窗口端口实现在 `window/port.rs`），启动时注入 CoreRuntime。
- 允许留在原处的例外：Tauri Builder 与插件注册等应用组装代码留在 `lib.rs`、`main.rs`；窗口、托盘、Dock 的产品交互与 Tauri 窗口 API 留在 `window/`、`tray/`，但其中触发 OS 能力的调用（如打开外链、弹原生框）必须改调平台层；`notify`、`reqwest` 等跨平台库的常规使用不强制迁入。
- 新增平台能力时，在 `platform/` 按能力新建 `<名称>.rs`，一文件只做一件事，在 `platform/mod.rs` 挂载并写清模块注释；函数命名平铺直白，错误处理遵循下方 Rust 规范，不重复造公共方法。
- 各平台能力的支持矩阵与准入基线以文档仓《4.1.平台兼容与应用标识》为准；平台层模块地图与实现落点同步到《4.2.工程蓝图》《4.3.运行时实现细节》。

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
- 前端 TS 接口字段严格与 Rust 结构体同名，严禁做二次转换。
- 严禁在视图层/组件内裸写 `invoke` 或 `listen`，所有宿主 API 调用必须在 `@host-api`（`frontend/host-api`）下做强类型平铺封装。

## Vue 规范

- 本项目为 Tauri MPA 多窗口架构，一个 HTML 即一个独立页面，严禁引入 Router 与 Pinia。
- Vue 组件文件名与标签统一使用 PascalCase（如 `NavSidebar.vue`，`<NavSidebar />`）。
- 组件统一使用 `<script setup lang="ts">`。
- 响应式状态统一使用 `ref()`，严禁使用 `reactive()`。
- 计算属性与监听器逻辑一律平铺展开，禁用晦涩单行简写。

## 测试分级规范

- 简短私有逻辑 → 源码底部（`#[cfg(test)] mod tests`）；
- 复杂单测与大量 Mock → 同级单文件（`tests.rs` / `*.test.ts`）；
- 黑盒集成测试 → 根目录 `tests/`。

## 交付验证协议

改动完成后，按改动范围在终端完成对应验证，达到 0 Warning(s), 0 Error(s) 后方可交付：

```bash
# 改动 Rust 后执行：
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# 改动前端后执行：
bun run test
bun run typecheck

# 改动契约类型后执行：
bun run typegen
bun run fix
```

契约类型定义在 `crates/core/src/contract/`，生成物位于 `frontend/shared/types/`，由 `frontend` 中的项目共用；生成目录不纳入版本管理，`dev` / `build` / `test` / `typecheck` 前会自动重新生成。
