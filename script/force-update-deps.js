/* 脚本：强制依赖更到最新 + 干净构建
 *
 * 做两件事：
 *   1. 清空依赖缓存（根 node_modules + 根 target）
 *   2. 重新安装并构建（bun install + cargo build）
 *
 * 锁文件（bun.lock / Cargo.lock）不手动删，交给包管理器自己判断是否需要更新。
 * Bun workspace 和 Cargo workspace 都是根控结构，只删根目录即可，子包/子 crate 自动同步。
 *
 * 运行：bun run f-update
 * 零 node_modules 依赖，仅用 Node 内置模块，跨平台。
 */

import { rmSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(fileURLToPath(new URL(".", import.meta.url)), "..");

function remove(target) {
  console.info(`rm -rf ${target}`);
  rmSync(target, { recursive: true, force: true });
}

function run(command, args) {
  const display = [command, ...args].join(" ");
  console.info(`> ${display}`);
  const result = spawnSync(command, args, { cwd: root, stdio: "inherit" });
  if (result.error) {
    throw result.error;
  }
  if (result.status !== 0) {
    throw new Error(`命令失败（退出码 ${result.status}）：${display}`);
  }
}

// === 清理 ===
remove(join(root, "node_modules")); // 根删了，workspace 所有子包的依赖都没了
remove(join(root, "target")); // Cargo workspace 产物统一在根

// === 重建 ===
run("bun", ["install"]); // 恢复前端依赖，锁文件有变动时自动更新
run("cargo", ["build"]); // Rust 干净构建

console.info("完成。");
