/* 脚本：强制依赖更到最新
等价于：
rm -rf node_modules bun.lock && bun update
cd src-tauri && rm -rf target Cargo.lock && cargo update && cargo build

运行：bun script/force-update-deps.js
零 node_modules 依赖，仅用 Node 内置模块，跨平台（Windows / macOS / Linux）。
运行该脚本时建议退出 VSCode 等编辑器，避免锁文件被占用。
 wt -d ./

 open -a Terminal .
*/

import { rmSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = dirname(fileURLToPath(import.meta.url));
const root = join(scriptDir, "..");
const tauriDir = join(root, "src-tauri");

function remove(target) {
  console.info(`rm -rf ${target}`);
  rmSync(target, { recursive: true, force: true });
}

// 用数组参数 + shell:false 直接 spawn，不经过 cmd.exe / /bin/sh，
// 避免不同平台 shell 的解析差异；Windows 下 Node 会自动按 PATHEXT 找到 *.exe。
function run(command, args, cwd) {
  const display = [command, ...args].join(" ");
  const tag = cwd ? `  (cwd: ${cwd})` : "";
  console.info(`> ${display}${tag}`);
  const result = spawnSync(command, args, { cwd, stdio: "inherit" });
  if (result.error) {
    throw result.error;
  }
  if (result.status !== 0) {
    throw new Error(`命令失败（退出码 ${result.status}）：${display}`);
  }
}

// 前端：清依赖和锁文件，再更新
remove(join(root, "node_modules"));
remove(join(root, "bun.lock"));
run("bun", ["update"], root);

// Rust：清 target 和 Cargo.lock，再更新并构建
remove(join(tauriDir, "target"));
remove(join(tauriDir, "Cargo.lock"));
run("cargo", ["update"], tauriDir);
run("cargo", ["build"], tauriDir);

console.info("完成。");
