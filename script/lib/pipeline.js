/**
 * 预编译流程：按顺序调用各构建步骤函数。
 * 由 script/precompile.js 与 script/dev.js 共用，避免两处维护同一份顺序。
 */

import { buildI18n, buildThemes, buildUiOrigin } from "./builds.js";
import { buildPluginApi } from "./plugin-api.js";
import { generateTypes } from "./typegen.js";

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

// 按顺序执行全部预编译步骤，任一步失败直接抛错。
export function runPrecompile() {
  for (const step of steps) {
    console.info(`\n── ${step.label} ──`);
    step.action();
  }
}
