/* 脚本：同步文档
1. 检测旁边 more-lore 项目的 git 状态（未提交 / 未推送 / 未拉取 任一存在则报错退出）
2. 清空本地 doc/more-lore 目录
3. 从 more-lore/1.CogX 复制 4 份文件到 doc/more-lore

运行：bun script/sync-docs.js
零 node_modules 依赖，仅用 Node 内置模块，跨平台（Windows / macOS / Linux）。
*/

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
  "3.设备兼容与应用标识.md",
  "4.架构实现与工程蓝图.md",
];

function fail(message) {
  throw new Error(message);
}

// 直接 spawn 不经过 shell，跨平台一致
function run(command, args, cwd, capture = false) {
  const display = [command, ...args].join(" ");
  const tag = cwd ? `  (cwd: ${cwd})` : "";
  console.info(`> ${display}${tag}`);
  const result = spawnSync(command, args, {
    cwd,
    stdio: capture ? ["inherit", "pipe", "pipe"] : "inherit",
  });
  if (result.error) {
    fail(`执行失败：${display}\n${result.error.message}`);
  }
  if (result.status !== 0) {
    fail(`命令失败（退出码 ${result.status}）：${display}`);
  }
  return result.stdout?.toString().trim() ?? "";
}

function checkGitClean(cwd) {
  // 未提交改动
  const dirty = run("git", ["status", "--porcelain"], cwd, true);
  if (dirty) {
    fail(`存在未提交改动：\n${dirty}`);
  }

  // 未配置 upstream 则跳过推送/拉取检测
  const hasUpstream = spawnSync(
    "git",
    ["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    { cwd },
  );
  if (hasUpstream.status !== 0) {
    console.info("  (未配置 upstream，跳过推送/拉取检测)");
    return;
  }

  // 未推送
  const unpushed = run("git", ["rev-list", "--count", "@{u}..HEAD"], cwd, true);
  if (unpushed !== "0") {
    fail(`存在 ${unpushed} 个未推送提交`);
  }

  // 未拉取
  const unpulled = run("git", ["rev-list", "--count", "HEAD..@{u}"], cwd, true);
  if (unpulled !== "0") {
    fail(`存在 ${unpulled} 个未拉取提交`);
  }
}

// 1. git 状态检测
if (!existsSync(srcDir)) {
  fail(`源目录不存在：${srcDir}`);
}
checkGitClean(srcDir);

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
