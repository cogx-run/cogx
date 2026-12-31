/**
 * 全量检查入口：只做校验与重新生成派生文件，不自动修复源码（自动修复用 bun run fix）；
 * 预编译步骤会按根 package.json 校正版本号并重建生成物，发布前打 tag 的版本比对由 script/version.js --check 负责。
 * 顺序：内置主题校验 → 预编译（含版本同步）→ 前端 lint/格式检查 → 前端单测 → 前端类型检查 → Rust fmt/test/clippy。
 * 传 --rust 只跑 Rust 部分（供 bun run check:rust 使用）。
 *
 * 运行：bun run check / bun run check:rust
 */

import { existsSync } from "node:fs";
import { join } from "node:path";
import { buildAll, checkThemes } from "./lib/build.js";
import { BUN, ROOT } from "./lib/env.js";
import { run } from "./lib/run.js";

const rustOnly = process.argv.includes("--rust");

if (!rustOnly) {
  checkThemes();
  buildAll();
  run("bunx", ["oxlint"]);
  run("bunx", ["oxfmt", "--check", "."]);
  run(BUN, ["test"]);
  run("bunx", ["tsc", "-p", "frontend/plugin-api/tsconfig.json", "--noEmit"]);
  run("bunx", ["tsc", "-p", "frontend/ui-api/tsconfig.json", "--noEmit"]);
  run("bunx", ["vue-tsc", "-b", "frontend/ui-origin/tsconfig.json"]);
} else if (!existsSync(join(ROOT, "assets", "i18n", "zh-cn.json"))) {
  // 干净检出时 Rust 内嵌资源尚未生成，先补一次预编译。
  buildAll();
}

run("cargo", ["fmt", "--all", "--", "--check"]);
run("cargo", ["test", "--workspace"]);
run("cargo", ["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]);
