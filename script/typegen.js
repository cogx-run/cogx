/**
 * 生成前端共享 TypeScript 类型。
 * 顺序：运行 core 的 ts-rs 导出测试 → 输出到 frontend/shared/types。
 *
 * 运行：bun run typegen
 * 零 node_modules 依赖，仅用 Node 内置模块，跨平台。
 */

import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const root = resolve(scriptDirectory, "..");
const outputDirectory = join(root, "frontend", "shared", "types");

// 生成前先清空输出目录，避免已删除的契约类型残留。
rmSync(outputDirectory, { recursive: true, force: true });
mkdirSync(outputDirectory, { recursive: true });

const display = "cargo test -p cogx-core export_bindings";
console.info(`> ${display}`);

const result = spawnSync("cargo", ["test", "-p", "cogx-core", "export_bindings"], {
  cwd: root,
  stdio: "inherit",
});

if (result.error) {
  throw result.error;
}

if (result.status !== 0) {
  throw new Error(`类型生成失败（退出码 ${result.status}）：${display}`);
}

if (!existsSync(outputDirectory) || readdirSync(outputDirectory).length === 0) {
  throw new Error(`未生成任何类型文件：${outputDirectory}`);
}

console.info("\n完成，类型已输出到 frontend/shared/types。");
