# CogX

> **去中心化的个人副屏娱乐工作台 · 微内核源码仓库** \
> 详细设计标准、插件 API 契约与使用手册请查阅官方网站：[https://cogx.run](https://cogx.run)

---

## 🛠️ 前置环境

在本地拉取代码并构建前，请确保开发环境已就绪：

- **Rust** edition 2024 (`rustup default stable`)
- **Node.js**：`>= 26`
- **Package Manager**：`pnpm >= 12`
- **操作系统依赖**：详见 [Tauri 2](https://v2.tauri.app/) 官方前置指引

---

## 🚀 快速开始

### 1. 克隆仓库与安装依赖

```bash
git clone https://github.com/cogx-run/cogx.git
cd cogx
pnpm install
```

### 2. 启动桌面端调试

```bash
pnpm tauri dev
```

### 3. 构建发布包

```bash
pnpm tauri build
```

编译产物将生成在 `src-tauri/target/release/bundle/` 目录下。

---

## 📂 仓库核心架构速览

```text
cogx/
├── src-tauri/               ── Rust 2024 微内核
│   ├── src/                 ── 多工作区管理、二元权限网关、存储防抖刷盘、cogx:// 协议注册
│   └── Cargo.toml
├── src/                     ── 前端三视窗原生 MPA 入口 (零前端打包链，原生 ESM)
│   ├── index.html           ── 主工作台 (常驻挂件容器)
│   ├── settings.html        ── 单例设置安全岛 (工作区/权限仲裁/热熔断)
│   └── widget.html          ── 独立悬浮挂件窗
├── package.json
└── tauri.conf.json          ── Tauri 2 核心视窗与特权配置
```

---

## 📄 开发者授权与分发准则

- **代码授权**：底座核心代码基于 [Apache-2.0](./LICENSE) 协议完全开源，允许自由修改、重新编译与定制分发。
- **品牌与商标保留**：根据 Apache-2.0 第 6 条，本仓库不包含任何商标授权。“CogX” 品牌、考格形象、`cogx.run` 官方域名及官方精选商店资产由创始人团队独立保留。二开或衍生发行版请去除官方专属品牌标识。
