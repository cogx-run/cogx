#!/usr/bin/env node

import { execa } from "execa";
import { rm } from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const projectRoot = path.resolve(scriptDir, "..");

async function main() {
  console.info("正在清理依赖目录和锁文件...");
  await Promise.all([
    rm(path.join(projectRoot, "node_modules"), { recursive: true, force: true }),
    rm(path.join(projectRoot, "pnpm-lock.yaml"), { force: true }),
    rm(path.join(projectRoot, "src-tauri", "Cargo.lock"), { force: true }),
  ]);

  console.info("正在更新 pnpm 依赖...");
  await execa("pnpm", ["update"], { cwd: projectRoot, stdio: "inherit" });

  console.info("正在更新 Cargo 依赖...");
  await execa("cargo", ["update"], {
    cwd: path.join(projectRoot, "src-tauri"),
    stdio: "inherit",
  });
}

main().catch((error) => {
  console.error("依赖更新失败:", error.message);
  process.exitCode = 1;
});
