import process from "node:process";
import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vite";

const host = process.env.TAURI_DEV_HOST;
const isDebug = process.env.TAURI_ENV_DEBUG === "true";

// https://vite.dev/config/
export default defineConfig({
  plugins: [vue()],

  // 让 TAURI_ENV_* 变量可以在前端代码中通过 import.meta.env 读取
  envPrefix: ["VITE_", "TAURI_ENV_"],

  // 不清屏，避免遮挡 Rust 侧的编译错误
  clearScreen: false,

  server: {
    // Tauri 依赖固定端口
    port: 9998,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // Rust 侧由 cargo 监听，Vite 无需重复监听
      ignored: ["**/src-tauri/**"],
    },
  },

  build: {
    // 对齐各平台 Tauri 内置 WebView：Windows WebView2 / macOS & Linux WebKit
    target: process.env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari13",
    // 调试构建不压缩、保留 sourcemap
    minify: !isDebug,
    sourcemap: isDebug,
  },
});
