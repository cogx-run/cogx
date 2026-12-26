/**
 * 更新 Bun / Cargo workspace 依赖并执行干净构建。
 *
 * 清理根锁文件、workspace 构建产物，再依次更新 Bun 依赖、更新 Cargo 依赖、
 * 执行统一预编译并构建 Rust workspace。
 *
 * 运行：bun run f-update
 */

import { rmSync } from "node:fs";
import { join } from "node:path";
import { BUN, ROOT } from "./lib/env.js";
import { run } from "./lib/run.js";

function remove(relativePath) {
  const target = join(ROOT, relativePath);
  console.info(`清理 ${relativePath}`);
  rmSync(target, { recursive: true, force: true });
}

for (const path of [
  "bun.lock",
  "Cargo.lock",
  "target",
  "src-tauri/target",
  "assets/ui",
  "assets/plugin-api",
]) {
  remove(path);
}

run(BUN, ["update"]);
run("cargo", ["update"]);
run(BUN, ["run", "precompile"]);
run("cargo", ["build"]);

console.info("完成。");
