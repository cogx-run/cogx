/**
 * 依赖更新与干净构建：先删干净全部生成物、锁文件与构建产物，再更新 Bun / Cargo 依赖、
 * 执行预编译并构建 Rust workspace。
 *
 * 运行：bun run f-update
 */

import { rmSync } from "node:fs";
import { join } from "node:path";
import { buildAll } from "./lib/build.js";
import { BUN, ROOT } from "./lib/env.js";
import { GENERATED_PATHS } from "./lib/generated.js";
import { run } from "./lib/run.js";

function remove(relativePath) {
  const target = join(ROOT, relativePath);
  console.info(`清理 ${relativePath}`);
  rmSync(target, { recursive: true, force: true });
}

for (const path of ["bun.lock", "Cargo.lock", "target", "src-tauri/target", ...GENERATED_PATHS]) {
  remove(path);
}

run(BUN, ["update"]);
run("cargo", ["update"]);
buildAll();
run("cargo", ["build"]);

console.info("完成。");
