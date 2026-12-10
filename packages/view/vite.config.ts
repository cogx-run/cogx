import process from "node:process";
import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vite";

const host = process.env.TAURI_DEV_HOST;
const isDebug = process.env.TAURI_ENV_DEBUG === "true";

// 蓝图 5 大专职视口，全部声明为 Vite MPA 入口。
// control.html 是全工程唯一的 Vue 3.5 重型管理台。
// 其余 4 个暂为空壳（后续用纯 TS 填充）。
const entries = {
  control: "control.html",
  workspace: "workspace.html",
  solo: "solo.html",
  split: "split.html",
  dialog: "dialog.html",
};

export default defineConfig({
  plugins: [vue()],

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
    // MPA：5 个 HTML 物理入口统一编译。
    rollupOptions: {
      input: entries,
    },

    // 使用各平台最低支持的 WebView 目标版本。
    target: process.env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari13",
    // 调试构建关闭压缩并保留 sourcemap。
    minify: !isDebug,
    sourcemap: isDebug,
  },
});
