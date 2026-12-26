/**
 * 契约类型生成：运行 core 的 ts-rs 导出测试，把结果输出到 frontend/shared/types。
 * 由 precompile 与 check 共用；生成前先清空输出目录，避免已删除的契约类型残留。
 */

import { existsSync, mkdirSync, readdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { ROOT } from "./env.js";
import { run } from "./run.js";

const outputDirectory = join(ROOT, "frontend", "shared", "types");

// 清空并重新生成共享 TypeScript 类型；生成结果为空时抛错。
export function generateTypes() {
  rmSync(outputDirectory, { recursive: true, force: true });
  mkdirSync(outputDirectory, { recursive: true });
  run("cargo", ["test", "-p", "cogx-core", "export_bindings"]);
  if (!existsSync(outputDirectory) || readdirSync(outputDirectory).length === 0) {
    throw new Error(`未生成任何类型文件：${outputDirectory}`);
  }
  console.info("\n完成，类型已输出到 frontend/shared/types。");
}
