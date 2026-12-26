/**
 * 各子项目的构建步骤：只负责调用各自的构建入口，不做流程编排。
 * 顺序由 script/precompile.js 决定。
 */

import { BUN } from "./env.js";
import { run } from "./run.js";

// 构建共享字典：@cogx/i18n → assets/i18n/。
export function buildI18n() {
  run(BUN, ["run", "--filter", "@cogx/i18n", "build"]);
}

// 构建内置主题与基础样式：@cogx/origin-themes → assets/themes/ 与 assets/system/cogx-base.css。
export function buildThemes() {
  run(BUN, ["run", "--filter", "@cogx/origin-themes", "build"]);
}

// 构建宿主界面：@cogx/ui-origin → assets/ui/built-in.origin/。
export function buildUiOrigin() {
  run(BUN, ["run", "--filter", "@cogx/ui-origin", "build"]);
}
