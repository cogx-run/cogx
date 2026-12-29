/**
 * 构建入口：执行 Tauri 发布构建；构建前由 Tauri 钩子调用 `bun run precompile`。
 * 预编译与构建分开，预编译可被 dev、check、f-update 与构建钩子复用。
 *
 * 运行：bun run build
 */

import { BUN } from "./lib/env.js";
import { run } from "./lib/run.js";

run(BUN, ["run", "tauri", "build"]);
