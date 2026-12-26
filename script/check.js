/**
 * 前端统一检查入口：按顺序调用各检查步骤函数。
 * 顺序：契约类型 typegen → 内置主题校验 → 单元测试 → 类型检查 → 自动修复。
 * 自动修复（bun run fix）放在最后执行；Rust 侧检查用 bun run check:rust。
 *
 * 运行：bun run check
 */

import { checkThemes, fixFrontend, runTests, typecheck } from "./lib/checks.js";
import { generateTypes } from "./lib/typegen.js";

const steps = [
  { label: "契约类型 typegen", action: generateTypes },
  { label: "内置主题校验", action: checkThemes },
  { label: "单元测试", action: runTests },
  { label: "类型检查", action: typecheck },
  { label: "自动修复", action: fixFrontend },
];

for (const step of steps) {
  console.info(`\n── ${step.label} ──`);
  step.action();
}

console.info("\n前端检查完成。");
