/**
 * 构建入口：执行 Tauri 发布构建；Tauri 钩子会先调用 `--assets` 预编译全部随包资源。
 * 前端不单独构建，整个仓库作为一个整体产出。
 *
 * 运行：bun run build（Tauri 构建前自动执行 bun ./script/build.js --assets）
 */

import { buildAll } from "./lib/build.js";
import { BUN } from "./lib/env.js";
import { run } from "./lib/run.js";

if (process.argv.includes("--assets")) {
  buildAll();
} else {
  run(BUN, ["run", "tauri", "build"]);
}
