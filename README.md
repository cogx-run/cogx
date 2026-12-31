# CogX

[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](./LICENSE)
[![Tauri](https://img.shields.io/badge/Tauri-2.x-brightgreen.svg)](https://tauri.app)
[![Web](https://img.shields.io/badge/Web-ES2023-orange.svg)](https://developer.mozilla.org)

> **万物皆插件，数据皆本地。**
> 官网：[cogx.run](https://cogx.run) | 代码组织：[github.com/cogx-run](https://github.com/cogx-run)

CogX 是专为现代 Web 开发者打造的轻量级桌面底座。无需学习专有 DSL，使用纯标准 HTML / JS 即可开发拥有系统原生特权的桌面应用。

---

## ⚡ 极速入门：30 秒写一个插件

创建一个包含 `index.html` 的普通文件夹，在控制中心导入即可运行：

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
          await cogx.storage.write({ path: "count", content: count });
        }
      };
    </script>
  </body>
</html>
```

## 🛠️ 本地构建与运行

### 依赖环境

- **Rust** >= 1.101（通过 [rustup](https://rustup.rs/) 安装）
- **Tauri** >= v2.13
- **Bun** >= 1.5

Windows 还需要安装 [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)（勾选“使用 C++ 的桌面开发”）；

WebView2 通常已随 Windows 10（1803 及以上）预装。其他平台的系统依赖请参照 [Tauri 官方先决条件](https://v2.tauri.app/start/prerequisites/)。

### 启动命令

```bash
# 1. 克隆代码仓库
git clone https://github.com/cogx-run/cogx.git
cd cogx

# 2. 安装依赖
bun install && cargo build

# 3. 启动
bun run dev

# 4. 打包
bun run package
```

### 版本发布

```bash
# 1. 同步版本号（tauri.conf.json / package.json / Cargo.toml / Cargo.lock）
bun run version 0.2.0

# 2. 提交改动并推送 tag，GitHub Actions 自动构建 Windows 与 macOS 包并创建 Release
git tag v0.2.0 && git push origin v0.2.0
```

macOS 下启动拦截：
打开“系统设置 → 隐私与安全性”，点“仍要打开”，或在终端执行一次：`xattr -dr com.apple.quarantine /Applications/CogX.app` 之后即可正常启动。

---

## ⚖️ 许可证与知识产权 (License & IP)

- **底座代码**：遵循 [Apache License 2.0](./LICENSE) 协议完全开源，允许自由商用、修改与分发。
- **插件版权**：基于 CogX 开发的插件属于独立作品，**支持闭源或独立商业化销售**，无开源传染约束。
- **商标保护**：“CogX” 名称、官方徽标及应用图标受商标法保护，不包含在 Apache 2.0 授权内。
- **专有 IP 保留**：信差“莫尔 (More)”、机械鸟“考格 (Cog)”的世界观角色设定与《莫尔：桌面旅人》相关美术/音频资产为官方独占专有资产，**保留所有权利**。
