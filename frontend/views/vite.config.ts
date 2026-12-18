import process from "node:process";
import { fileURLToPath, URL } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vite";

const host = process.env.TAURI_DEV_HOST;
const isDebug = process.env.TAURI_ENV_DEBUG === "true";

// 窗口入口均声明为 Vite MPA 入口：控制中心、工作区主窗、Dock、确认浮窗、分屏预设与通知卡窗。
const entries = {
  control: "control.html",
  workspace: "workspace.html",
  dock: "dock.html",
  dialog: "dialog.html",
  presets: "presets.html",
  notify: "notify.html",
};

export default defineConfig({
  plugins: [vue(), tailwindcss()],

  // 与 tsconfig 保持一致的路径别名：@src 指向源码，@shared 指向共享类型根目录。
  resolve: {
    alias: {
      "@src": fileURLToPath(new URL("./src", import.meta.url)),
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
    // MPA：6 个 HTML 物理入口统一编译。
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
