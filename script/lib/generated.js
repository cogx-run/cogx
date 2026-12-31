/**
 * 生成物清单：构建与预编译会重新生成的全部路径。
 * f-update 清理与 .gitignore 忽略规则都以此为准，新增生成物时只改这里。
 */

/// 构建产物与生成文件（相对仓库根）。
export const GENERATED_PATHS = [
  "assets/i18n",
  "assets/plugin-api",
  "assets/themes",
  "assets/ui",
  "frontend/plugin-api/cogx.d.ts",
  "frontend/plugin-api/src/plugin-events.generated.d.ts",
  "frontend/shared/types",
];
