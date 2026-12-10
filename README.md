# CogX

[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](./LICENSE)
[![Tauri](https://img.shields.io/badge/Tauri-2.x-brightgreen.svg)](https://tauri.app)
[![Web](https://img.shields.io/badge/Web-ES2022+-orange.svg)](https://developer.mozilla.org)

> **万物皆插件，数据皆本地。**
> 官网：[cogx.run](https://cogx.run) | 代码组织：[github.com/cogx-run](https://github.com/cogx-run)

CogX 是专为现代 Web 开发者打造的轻量级桌面底座。无需学习专有 DSL，使用纯标准 HTML / JS 即可开发拥有系统原生特权的桌面应用。

---

## ⚡ 极速入门：30 秒写一个插件

创建一个包含 `index.html` 的普通文件夹，拖入 CogX 即可运行：

```html
<!DOCTYPE html>
<html>
  <head>
    <meta charset="UTF-8" />
    <title>极简计数器</title>
  </head>
  <body>
    <button id="btn">点击: 0</button>
    <script>
      let count = 0;
      const btn = document.getElementById("btn");
      btn.onclick = async () => {
        count++;
        btn.textContent = `点击: ${count}`;
        // 存盘至工作区本地磁盘，断电零损坏
        if (window.cogx) {
          await cogx.storage.set({ key: "count", value: count });
        }
      };
    </script>
  </body>
</html>
```

## 🛠️ 本地构建与运行

### 依赖环境

- **Rust** >= 1.100
- **Tauri** >= v2.13
- **Bun** >= 1.4（前端工具链统一使用 Bun）
- **TypeScript** >= 6.0
- **Vue** >= 3.5（无 Router / Pinia）
- **Tailwind CSS** >= 4.3
- 操作系统对应的 WebView 运行时（Windows WebView2 / macOS WebKit / Linux WebKitGTK）

### 启动命令

```bash
# 1. 克隆代码仓库
git clone https://github.com/cogx-run/cogx.git
cd cogx

# 2. 安装前端依赖
bun install

# 3. 启动本地桌面端开发环境
bun run tauri dev
```

---

## ⚖️ 许可证与知识产权 (License & IP)

- **底座代码**：遵循 [Apache License 2.0](./LICENSE) 协议完全开源，允许自由商用、修改与分发。
- **插件版权**：基于 CogX 开发的插件属于独立作品，**天然支持闭源或独立商业化销售**，无开源传染约束。
- **商标保护**：“CogX” 名称、官方徽标及应用图标受商标法保护，不包含在 Apache 2.0 授权内。
- **专有 IP 保留**：信差“莫尔 (More)”、机械鸟“考格 (Cog)”的世界观角色设定与《莫尔：桌面旅人》相关美术/音频资产为官方独占专有资产，**保留所有权利（All Rights Reserved）**。
