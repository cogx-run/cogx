# CogX

> **万物皆插件，数据皆本地。**
> _Plugin-Everything, Local-First._

官方网站：[https://cogx.run](https://cogx.run)

---

## CogX 是什么

CogX 是一个 **以任意本地目录为工作区、万物皆插件、数据皆本地的桌面扩展坞**。

它不取代现有工具。工程仓库、笔记库或普通文件夹都能直接挂载，并继续配合 Git、VS Code、Obsidian、网盘或 U 盘使用。

- **桌面工具**：待办、便签、番茄钟和网页小窗，不必为每件小事安装大型软件。
- **AI 生成即用**：把 AI 生成的 `main.js` 粘贴进 CogX，一键启用。
- **娱乐陪伴**：叙事桌宠、放置游戏等轻量插件常驻桌面。
- **统一管理**：控制中心和 CLI 共用 Rust core，管理工作区、插件、权限、数据和日志。

插件默认禁用，高风险权限默认关闭。能禁用的全部禁用，必须开放的能力走 Rust API，网络按域名授权；无法完全禁用的风险，通过 Rust 静态 JS 扫描披露。

CogX 基于 **Rust + 系统 WebView** 开发，是《莫尔：桌面旅人》的技术底座，也是一个独立的应用程序。

---

## 前置环境

```bash
rustc --version
# >= 1.100.0

node -v
# >= v26.x

pnpm -v
# >= 12.x
```

> **操作系统依赖**：详见 [Tauri 2](https://v2.tauri.app/) 官方前置指引

---

## 快速开始

```bash
# 1.获取源码与安装依赖
git clone https://github.com/cogx-run/cogx.git
cd cogx
pnpm install

# 2. 启动桌面端调试
pnpm tauri dev

# 3. 构建发布包
pnpm tauri build

# 按 manifest 版本范围更新到最新兼容版本
shx rm -rf pnpm-lock.yaml node_modules src-tauri/Cargo.lock
pnpm update
cargo update --manifest-path src-tauri/Cargo.toml
```

编译产物位于在 `src-tauri/target/release` 目录下。

---

## 代码约定

项目处于快速开发阶段，目录结构随时调整，因此这里不列文件树，以免过期误导。

核心管理逻辑放在 Rust core，控制中心和 CLI 不重复实现业务规则。插件只通过公开的 `ctx` API 使用宿主能力。

---

## 进一步了解

设计文档维护在 [`doc/`](./doc) 目录：

- [`doc/CogX白皮书.md`](./doc/CogX白皮书.md)：产品定位、设计原则、安全边界、发行版与演进路线。
- [`doc/CogX开发规范.md`](./doc/CogX开发规范.md)：Rust core、插件包、工作区、权限、`ctx` API、窗口、CLI 与阶段一验收标准。

---

## 开发者授权与分发准则

- **代码授权**：底座核心代码基于 [Apache-2.0](./LICENSE) 协议开源，允许自由修改、重新编译与定制分发。
- **品牌与商标保留**：本仓库不包含商标授权。「CogX」品牌、考格形象、`cogx.run` 域名及官方源资产由创始人与运营主体保留，衍生发行版请去除官方品牌标识。
- **分发开放**：插件目录结构与加载规则公开，任意渠道获得的合规 `.zip` 插件包都可离线导入。官方源是推荐入口，不是唯一入口。
