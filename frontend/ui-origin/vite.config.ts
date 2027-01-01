import { readFileSync } from "node:fs";
import process from "node:process";
import { fileURLToPath, URL } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vite";

const host = process.env.TAURI_DEV_HOST;
const isDebug = process.env.TAURI_ENV_DEBUG === "true";
// 版本号以根 package.json 为唯一基准（预编译第一步会同步到各处），构建时注入前端。
const rootPackage = JSON.parse(
  readFileSync(fileURLToPath(new URL("../../package.json", import.meta.url)), "utf8"),
) as { version?: unknown };
const appVersion = typeof rootPackage.version === "string" ? rootPackage.version : "0.0.0";

// 蓝图 7 个窗口入口，全部声明为 Vite MPA 入口。
// index.html 是全工程唯一的 Vue 3.5 重型管理台。
// 其余入口用原生 TypeScript 或独立 Vue 组件挂载；dialog.html 用 type 参数区分确认与通知。
const entries = {
  control: "index.html",
  workspace: "workspace.html",
  dock: "dock.html",
  dialog: "dialog.html",
  presets: "presets.html",
  file: "file.html",
  detail: "detail.html",
};

export default defineConfig({
  plugins: [vue(), tailwindcss()],

  // 前端全局常量：应用版本号供引导页等宿主界面展示。
  define: {
    __COGX_VERSION__: JSON.stringify(appVersion),
  },

  // 与 tsconfig 保持一致的路径别名：@src 指向本包源码，@cogx/ui-api 指向独立宿主 API 项目，
  // @cogx/shared 指向共享根目录，@cogx 兜底指向 frontend 根。
  resolve: {
    alias: [
      { find: /^@src\//, replacement: `${fileURLToPath(new URL("./src", import.meta.url))}/` },
      {
        find: /^@cogx\/ui-api$/,
        replacement: fileURLToPath(new URL("../ui-api/src/index.ts", import.meta.url)),
      },
      {
        find: /^@cogx\/shared\//,
        replacement: `${fileURLToPath(new URL("../shared", import.meta.url))}/`,
      },
      {
        find: /^@cogx\/i18n$/,
        replacement: fileURLToPath(new URL("../i18n/index.ts", import.meta.url)),
      },
      {
        find: /^@cogx\//,
        replacement: fileURLToPath(new URL("../", import.meta.url)),
      },
    ],
  },

  // 让 Tauri 环境变量可通过 import.meta.env 使用。
  envPrefix: ["VITE_", "TAURI_ENV_"],

  // 保留终端输出，方便查看错误。
  clearScreen: false,

  server: {
    // 使用 Tauri 配置的固定端口。
    port: 5173,
    strictPort: true,
    // Tauri 为移动设备调试注入局域网地址。
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // Rust 文件由 Cargo 监听。
      ignored: ["**/src-tauri/**", "**/crates/**"],
    },
  },

  build: {
    // 构建产物统一输出到仓库根 assets/ui/built-in.origin，作为内置宿主界面。
    outDir: fileURLToPath(new URL("../../assets/ui/built-in.origin", import.meta.url)),
    // 开发监听模式不清空输出目录：避免删掉 Rust 构建脚本已内嵌的旧 hash 资源，或在编译期间制造文件缺失。
    emptyOutDir: process.env.COGX_UI_WATCH !== "1",

    // MPA：7 个 HTML 物理入口统一编译。
    rollupOptions: {
      input: entries,
    },

    // 统一锁定 ES2023，减少转译与垫片。
    target: "es2023",
    // 调试构建关闭压缩并保留 sourcemap。
    minify: !isDebug,
    sourcemap: isDebug,
  },
});
