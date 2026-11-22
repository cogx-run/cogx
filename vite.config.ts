import process from "node:process";
import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vite";

const host = process.env.TAURI_DEV_HOST;
const isDebug = process.env.TAURI_ENV_DEBUG === "true";

// https://vite.dev/config/
export default defineConfig({
  plugins: [vue()],

  // Tauri CLI 会注入 TAURI_ENV_* 变量，让它们能通过 import.meta.env 读取。
  // Vite 8 按 startsWith 匹配前缀，所以必须写 "TAURI_ENV_"，
  // 不能照抄文档里的 "TAURI_ENV_*"（星号不是通配符）
  envPrefix: ["VITE_", "TAURI_ENV_"],

  // 不清屏，避免遮挡 Rust 侧的编译错误
  clearScreen: false,

  server: {
    // Tauri 依赖固定端口，被占用时直接失败而不是自动换端口
    port: 9998,
    strictPort: true,
    // 真机（iOS/Android）调试时由 Tauri 注入局域网 IP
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
    // Tauri 2 各平台 WebView 的能力下限：
    // Windows 是 WebView2（Chromium 105+），macOS/Linux 是 WKWebView/WebKitGTK（Safari 13 级别）。
    // 不要跟着浏览器最新版本抬高 target，否则老系统上的 WebView 会直接语法报错；
    // 要用更新的 API，先确认目标平台的最低 WebView 版本。
    target: process.env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari13",
    // 调试构建不压缩并保留 sourcemap，方便在 WebView 开发者工具里定位原始代码
    minify: !isDebug,
    sourcemap: isDebug,
  },
});
