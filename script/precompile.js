/**
 * 统一预编译入口：在 dev 与 build 之前生成全部构建产物。
 * 具体步骤与顺序见 script/lib/pipeline.js。
 *
 * 运行：bun run precompile（bun run dev 会调用；bun run build 前由 Tauri 钩子调用）
 */

import { runPrecompile } from "./lib/pipeline.js";

runPrecompile();

console.info("\n预编译完成。");
