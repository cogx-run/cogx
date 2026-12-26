/**
 * 开发入口：预编译一次 → 监听 ui-origin 源码增量重建 → 启动 tauri dev。
 * 修改前端源码后手动刷新窗口查看效果；退出时一并结束监听进程。
 *
 * 运行：bun run dev
 */

import { spawn } from "node:child_process";
import { join } from "node:path";
import { BUN, ROOT } from "./lib/env.js";
import { runPrecompile } from "./lib/pipeline.js";

runPrecompile();

// 直接拉起 vite 可执行文件，退出时 kill 能精确回收，不产生孙进程。
const watcher = spawn(
  BUN,
  [join(ROOT, "node_modules", "vite", "bin", "vite.js"), "build", "--watch"],
  {
    cwd: join(ROOT, "frontend", "ui-origin"),
    stdio: "inherit",
    env: process.env,
  },
);

// 启动 Tauri 开发模式；Rust 改动由 Tauri CLI 自行重建。
const tauri = spawn(BUN, ["run", "tauri", "dev"], {
  cwd: ROOT,
  stdio: "inherit",
  env: process.env,
});

let stopping = false;

// 结束监听进程并退出当前脚本，避免留下孤儿进程。
function stop(code) {
  if (stopping) {
    return;
  }
  stopping = true;
  if (!watcher.killed) {
    watcher.kill();
  }
  if (!tauri.killed) {
    tauri.kill();
  }
  process.exit(code ?? 0);
}

// 监听进程意外退出时一并结束 tauri dev。
watcher.on("exit", (code) => {
  if (!stopping) {
    console.error(`[cogx] ui-origin 监听进程退出（退出码 ${code ?? "未知"}）`);
    stop(code ?? 1);
  }
});

tauri.on("exit", (code) => stop(code ?? 0));
process.on("SIGINT", () => stop(0));
process.on("SIGTERM", () => stop(0));
