/**
 * 统一预编译入口：在 dev 与 build 之前按顺序调用各构建步骤函数。
 * 顺序：i18n 共享字典 → 契约类型 typegen → 内置主题 → plugin-api 注入脚本 → ui-origin 宿主界面。
 * 任一步失败立即终止。
 *
 * 运行：bun run precompile（dev 与 build 前由 Tauri 钩子自动执行）
 */

import { buildI18n, buildThemes, buildUiOrigin } from "./lib/builds.js";
import { buildPluginApi } from "./lib/plugin-api.js";
import { generateTypes } from "./lib/typegen.js";

const steps = [
  { label: "i18n 共享字典（输出 assets/i18n）", action: buildI18n },
  { label: "契约类型 typegen（输出 frontend/shared/types）", action: generateTypes },
  { label: "内置主题与基础样式（输出 assets/themes 与 assets/system）", action: buildThemes },
  {
    label: "plugin-api 注入脚本与类型声明（输出 assets/plugin-api 与 cogx.d.ts）",
    action: buildPluginApi,
  },
  { label: "ui-origin 宿主界面（输出 assets/ui/built-in.origin）", action: buildUiOrigin },
];

for (const step of steps) {
  console.info(`\n── ${step.label} ──`);
  step.action();
}

console.info("\n预编译完成。");
