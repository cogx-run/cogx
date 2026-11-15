# CogX

> **你的第二块屏幕：本地优先、万物皆插件的去中心化副屏空间。**
> _Local-First, Plugin-Everything Sidecar Space._

---

## 💡 CogX 是什么？

CogX 是一个超轻量级的**桌面微内核副屏容器**。它不抢占你的主屏，常驻于屏幕一角：

- **极客效率台**：整合便签、待办、时钟、网页小窗，告别动辄几百兆的臃肿独立软件。
- **AI 零秒直出**：把需求丢给任何大模型，复制返回的代码，在设置面板点击**“从剪贴板导入”**，插件立刻在桌面上跑起来。
- **游戏陪伴营地**：官方原生支持叙事伴侣游戏《莫尔：桌面旅人》，陪伴你的每一次专注。

---

## ✨ 核心特性

- **极致轻量**：基于 **Rust 2024 + Tauri 2 + 原生 ESM**，拒绝 Electron 的内存膨胀。
- **本地优先（Local-First）**：所有数据均以透明明文（JSON / Markdown）存放在你选定的 `.cogx/` 目录，原生支持 Git 同步。
- **设置安全岛**：设置面板与插件运行处于物理独立进程。任意第三方代码挂起或报错，安全岛托盘秒开，一键熔断。
- **原生贴合技术**：外部网页声明 `meta.url` 即可原生内嵌，彻底解决传统 iframe 跨域与白屏问题。

---

## 🛠️ 插件极简示例 (`main.js`)

无需打包工具，纯原生 Web 标准：

```javascript
export const meta = {
  name: "极简点击器",
  icon: "⚡",
};

export default function (ctx) {
  let count = ctx.storage.get("count", 0);

  ctx.root.innerHTML = `
    <style>button { padding: 8px 16px; cursor: pointer; }</style>
    <button id="btn">点击次数: ${count}</button>
  `;

  ctx.root.querySelector("#btn").onclick = () => {
    count++;
    ctx.storage.set("count", count);
    ctx.root.querySelector("#btn").textContent = `点击次数: ${count}`;
    ctx.toast("保存成功");
  };
}
```

---

## 🚀 本地开发与构建

### 前置环境

- 安装 [Rust 2024](https://www.rust-lang.org/)
- 安装 [Node.js](https://nodejs.org/) (推荐 LTS)

### 快速启动

```bash
# 克隆仓库
git clone https://github.com/cogx-run/cogx.git
cd cogx

# 安装依赖并启动桌面端开发模式
npm install
npm run tauri dev
```

---

## 📄 开源协议与品牌说明

- **内核源码**：采用 [Apache-2.0](./LICENSE) 协议开源，欢迎自由集成与二开。
- **商业与品牌保留**：“CogX” 品牌名称、考格形象、官方商店资产归墨七及运营团队独立专有，开源协议不包含商标授权。
