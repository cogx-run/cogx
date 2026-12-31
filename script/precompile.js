/**
 * 预编译入口：同步版本号并生成全部随包资源、契约类型与前端产物。
 * 由 dev、check、f-update 与 Tauri 构建钩子共用；具体步骤见 script/lib/build.js。
 *
 * 运行：bun run precompile（脚本内的版本同步与其它预编译步骤一并自动执行）
 */

import { buildAll } from "./lib/build.js";

buildAll();
console.info("\n预编译完成。");
