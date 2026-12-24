/* 脚本：全工作区类型检查
顺序：plugin-api → ui-api → ui-origin（vue-tsc）
任一失败立即终止。

运行：bun script/typecheck.js
零 node_modules 依赖，仅用 Node 内置模块，跨平台。
*/

import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = dirname(fileURLToPath(import.meta.url));
const root = join(scriptDir, "..");

function run(command, args, cwd) {
  const display = [command, ...args].join(" ");
  const tag = cwd ? `  (cwd: ${cwd})` : "";
  console.info(`> ${display}${tag}`);
  const result = spawnSync(command, args, { cwd, stdio: "inherit" });
  if (result.error) {
    throw result.error;
  }
  if (result.status !== 0) {
    throw new Error(`类型检查失败（退出码 ${result.status}）：${display}`);
  }
}

console.info("── plugin-api ──");
run("bunx", ["tsc", "-p", "frontend/plugin-api/tsconfig.json", "--noEmit"], root);

console.info("\n── ui-api ──");
run("bunx", ["tsc", "-p", "frontend/ui-api/tsconfig.json", "--noEmit"], root);

console.info("\n── ui-origin ──");
run("bunx", ["vue-tsc", "-b", "frontend/ui-origin/tsconfig.json"], root);

console.info("\n完成，全部通过。");
