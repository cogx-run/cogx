/**
 * 构建入口：先预编译全部随包资源与前端产物，再执行 Tauri 发布构建。
 * 前端不单独构建，整个仓库作为一个整体产出。
 *
 * 运行：bun run build
 */

import { buildAll } from "./lib/build.js";
import { BUN } from "./lib/env.js";
import { run } from "./lib/run.js";

buildAll();
run(BUN, ["run", "tauri", "build"]);
