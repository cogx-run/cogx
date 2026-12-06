// 同步文档
// 1. 到旁边的 more-lore 项目执行 git pull
// 2. 清空本地 doc/more-lore 目录
// 3. 从 more-lore/1.CogX 复制 4 份文件到 doc/more-lore
//
// 运行：bun script/sync-docs.js
// 零 node_modules 依赖，仅用 Node 内置模块，跨平台（Windows / macOS / Linux）。
// 任一步出错（文件缺失、git pull 失败）立即抛错停止；git pull 无变动不算错误。

import { copyFileSync, existsSync, mkdirSync, rmSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = dirname(fileURLToPath(import.meta.url));
const root = resolve(scriptDir, "..");
const srcDir = resolve(root, "..", "more-lore", "1.CogX");
const destDir = join(root, "doc", "more-lore");

const files = [
  "1.功能说明.md",
  "2.插件规范.md",
  "3.设备兼容与应用标识说明.md",
  "4.架构实现与工程蓝图.md",
];

function fail(message) {
  throw new Error(message);
}

// 用数组参数 + shell:false 直接 spawn，不经过 cmd.exe / /bin/sh，
// 避免不同平台 shell 的解析差异；Windows 下 Node 会自动按 PATHEXT 找到 git.exe。
function run(command, args, cwd) {
  const display = [command, ...args].join(" ");
  const tag = cwd ? `  (cwd: ${cwd})` : "";
  console.info(`> ${display}${tag}`);
  const result = spawnSync(command, args, { cwd, stdio: "inherit" });
  if (result.error) {
    fail(`执行失败：${display}\n${result.error.message}`);
  }
  // 退出码 0（含「Already up to date」无变动）视为成功
  if (result.status !== 0) {
    fail(`命令失败（退出码 ${result.status}）：${display}`);
  }
}

// 1. git pull
if (!existsSync(srcDir)) {
  fail(`源目录不存在：${srcDir}`);
}
run("git", ["pull"], srcDir);

// 2. 清空本地目标目录
console.info(`rm -rf ${destDir}`);
rmSync(destDir, { recursive: true, force: true });

// 3. 校验源文件并复制
for (const name of files) {
  const src = join(srcDir, name);
  if (!existsSync(src)) {
    fail(`源文件不存在：${src}`);
  }
}

mkdirSync(destDir, { recursive: true });

for (const name of files) {
  const src = join(srcDir, name);
  const dest = join(destDir, name);
  console.info(`copy ${src} -> ${dest}`);
  copyFileSync(src, dest);
}

console.info("完成。");
