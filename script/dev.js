/**
 * 开发入口：预编译一次 → 监听 ui-origin 源码增量重建 → 启动 tauri dev。
 * 修改前端源码后手动刷新窗口查看效果；退出时一并结束监听进程。
 * 启动顺序：等监听进程完成首次构建后再拉起 tauri dev，避免并发生成/清空 assets 时 Rust 内嵌资源失败。
 *
 * 运行：bun run dev
 */

import { spawn } from "node:child_process";
import { join } from "node:path";
import { BUN, ROOT } from "./lib/env.js";
import { runPrecompile } from "./lib/pipeline.js";

runPrecompile();

let stopping = false;
let tauri = null;
let watcher = null;

// 结束监听进程并退出当前脚本，避免留下孤儿进程。
function stop(code) {
  if (stopping) {
    return;
  }
  stopping = true;
  if (watcher !== null && !watcher.killed) {
    watcher.kill();
  }
  if (tauri !== null && !tauri.killed) {
    tauri.kill();
  }
  process.exit(code ?? 0);
}

// 启动 Tauri 开发模式；Rust 改动由 Tauri CLI 自行重建。
function startTauri() {
  if (stopping || tauri !== null) {
    return;
  }
  tauri = spawn(BUN, ["run", "tauri", "dev"], {
    cwd: ROOT,
    stdio: "inherit",
    env: process.env,
  });
  tauri.on("exit", (code) => stop(code ?? 0));
}

// 监听模式不清空输出目录，避免与 Rust 构建脚本内嵌资源并发冲突。
watcher = spawn(BUN, [join(ROOT, "node_modules", "vite", "bin", "vite.js"), "build", "--watch"], {
  cwd: join(ROOT, "frontend", "ui-origin"),
  stdio: ["inherit", "pipe", "inherit"],
  env: { ...process.env, COGX_UI_WATCH: "1" },
});

let watcherBuilt = false;
let watcherLogBuffer = "";
watcher.stdout.on("data", (chunk) => {
  process.stdout.write(chunk);
  if (watcherBuilt) {
    return;
  }
  watcherLogBuffer += chunk.toString();
  if (watcherLogBuffer.includes("built in")) {
    watcherBuilt = true;
    watcherLogBuffer = "";
    startTauri();
  }
});

// 监听进程意外退出时一并结束 tauri dev。
watcher.on("exit", (code) => {
  if (!stopping) {
    console.error(`[cogx] ui-origin 监听进程退出（退出码 ${code ?? "未知"}）`);
    stop(code ?? 1);
  }
});

process.on("SIGINT", () => stop(0));
process.on("SIGTERM", () => stop(0));
