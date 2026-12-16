/**
 * 更新 Bun / Cargo workspace 依赖并执行干净构建。
 *
 * 清理根锁文件、workspace 构建产物，再依次更新 Bun 依赖、构建前端、
 * 更新 Cargo 依赖并构建 Rust workspace。
 *
 * 运行：bun run f-update
 */

import { rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const root = resolve(scriptDirectory, "..");

function remove(relativePath) {
  const target = join(root, relativePath);
  console.info(`清理 ${relativePath}`);
  rmSync(target, { recursive: true, force: true });
}

function run(label, command, args) {
  const display = `${label} ${args.join(" ")}`.trim();
  console.info(`> ${display}`);

  const result = spawnSync(command, args, {
    cwd: root,
    stdio: "inherit",
  });

  if (result.error) {
    throw result.error;
  }

  if (result.status !== 0) {
    const signal = result.signal ? `，信号 ${result.signal}` : "";
    throw new Error(`命令失败（退出码 ${result.status ?? "未知"}${signal}）：${display}`);
  }
}

for (const path of [
  "bun.lock",
  "Cargo.lock",
  "target",
  "src-tauri/target",
  "frontend/views/dist",
  "frontend/cogx-api/dist",
]) {
  remove(path);
}

run("bun", process.execPath, ["update"]);
run("bun", process.execPath, ["run", "views:build"]);
run("cargo", "cargo", ["update"]);
run("cargo", "cargo", ["build"]);

console.info("完成。");
