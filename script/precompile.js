/**
 * 预编译入口：生成全部随包资源、契约类型与前端产物。
 * 由 dev、check、f-update 与 Tauri 构建钩子共用；具体步骤见 script/lib/build.js。
 *
 * 运行：bun run precompile
 */

import { buildAll } from "./lib/build.js";

buildAll();
console.info("\n预编译完成。");
