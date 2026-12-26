/**
 * 各检查步骤：只负责调用对应工具，不做流程编排。
 * 顺序由 script/check.js 决定。
 */

import { BUN } from "./env.js";
import { run } from "./run.js";

// 校验内置主题与基础样式是否与生成器一致。
export function checkThemes() {
  run(BUN, ["run", "--filter", "@cogx/origin-themes", "check"]);
}

// 全工作区类型检查：plugin-api → ui-api → ui-origin（vue-tsc）。
export function typecheck() {
  console.info("── plugin-api ──");
  run("bunx", ["tsc", "-p", "frontend/plugin-api/tsconfig.json", "--noEmit"]);
  console.info("\n── ui-api ──");
  run("bunx", ["tsc", "-p", "frontend/ui-api/tsconfig.json", "--noEmit"]);
  console.info("\n── ui-origin ──");
  run("bunx", ["vue-tsc", "-b", "frontend/ui-origin/tsconfig.json"]);
  console.info("\n类型检查完成。");
}

// 运行全部前端单元测试。
export function runTests() {
  run(BUN, ["test"]);
}

// 前端自动修复：oxlint 修复 + oxfmt 格式化（对应 package.json 的 fix）。
export function fixFrontend() {
  run(BUN, ["run", "fix"]);
}
