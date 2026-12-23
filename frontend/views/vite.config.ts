import process from "node:process";
import { fileURLToPath, URL } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vite";

const host = process.env.TAURI_DEV_HOST;
const isDebug = process.env.TAURI_ENV_DEBUG === "true";

// 蓝图 5 个窗口入口，全部声明为 Vite MPA 入口。
// control.html 是全工程唯一的 Vue 3.5 重型管理台。
// 其余 4 个用原生 TypeScript 填充；dialog.html 用 type 参数区分确认与通知。
const entries = {
  control: "control.html",
  workspace: "workspace.html",
  dock: "dock.html",
  dialog: "dialog.html",
  presets: "presets.html",
};

export default defineConfig({
  plugins: [vue(), tailwindcss()],

  // 与 tsconfig 保持一致的路径别名：@src 指向视图源码，@host-api 指向独立宿主 API 项目，@shared 指向共享根目录。
  resolve: {
    alias: {
      "@src": fileURLToPath(new URL("./src", import.meta.url)),
      "@host-api": fileURLToPath(new URL("../host-api/src", import.meta.url)),
      "@shared": fileURLToPath(new URL("../shared", import.meta.url)),
    },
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
    // 构建产物统一输出到仓库根 assets/views，与 Rust 其他随包资源放在一起。
    outDir: fileURLToPath(new URL("../../assets/views", import.meta.url)),
    emptyOutDir: true,

    // MPA：5 个 HTML 物理入口统一编译。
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
