/**
 * 脚本公共环境：仓库根目录、当前 Bun 可执行文件路径与前端子目录。
 * 所有脚本步骤函数从这里取路径，避免各自重复推算。
 */

import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const libDirectory = dirname(fileURLToPath(import.meta.url));

// 仓库根目录：script/lib 往上两级。
export const ROOT = resolve(libDirectory, "..", "..");
// 当前 Bun 可执行文件路径，统一用它拉起 bun 子命令。
export const BUN = process.execPath;
// 前端各子包目录：源码与构建入口都在仓库内，不单独发布。
export const FRONTEND_DIR = join(ROOT, "frontend");
export const UI_ORIGIN_DIR = join(FRONTEND_DIR, "ui-origin");
