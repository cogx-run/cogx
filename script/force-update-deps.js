/* 脚本：更新依赖并干净构建
 *
 * 做三件事：
 *   1. 清理项目内依赖安装目录和构建产物（根 node_modules + 根 target）
 *   2. 按 manifest 中声明的版本范围更新依赖（bun update + cargo update）
 *   3. 干净构建（cargo build）
 *
 * 更新遵守 package.json 和 Cargo.toml 中声明的版本范围，不强制跨大版本升级。
 * 锁文件由包管理器更新；不清理 Bun / Cargo 全局缓存。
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
run("bun", ["update"]); // 按 package.json 版本范围更新并安装前端依赖
run("cargo", ["update"]); // 按 Cargo.toml 版本范围更新 Cargo.lock
run("cargo", ["build"]); // Rust 干净构建

console.info("完成。");
