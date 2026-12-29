/**
 * 自动修复入口：前端 lint 修复、前端格式化与 Rust 格式化。
 *
 * 运行：bun run fix
 */

import { run } from "./lib/run.js";

run("bunx", ["oxlint", "--fix"]);
run("bunx", ["oxfmt", "--write", "."]);
run("cargo", ["fmt", "--all"]);
