/**
 * 构建 plugin-api 两份注入脚本，输出到仓库根 assets/plugin-api。
 * 顺序：plugin-api-http.min.js → plugin-api-ipc.min.js。
 *
 * 运行：bun run plugin-api:build（或 bun script/build-plugin-api.js）
 */

import { spawnSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const root = resolve(scriptDirectory, "..");
const packageDirectory = join(root, "frontend", "plugin-api");
const outputDirectory = join(root, "assets", "plugin-api");

const targets = [
  { entry: "src/entries/http.ts", outfile: join(outputDirectory, "plugin-api-http.min.js") },
  { entry: "src/entries/ipc.ts", outfile: join(outputDirectory, "plugin-api-ipc.min.js") },
];

function runBuild(target) {
  const display = `bun build ${target.entry} --outfile=${target.outfile} --format=iife --minify`;
  console.info(`> ${display}`);
  const result = spawnSync(
    process.execPath,
    ["build", target.entry, `--outfile=${target.outfile}`, "--format=iife", "--minify"],
    {
      cwd: packageDirectory,
      stdio: "inherit",
    },
  );
  if (result.error) {
    throw result.error;
  }
  if (result.status !== 0) {
    throw new Error(`构建失败（退出码 ${result.status}）：${display}`);
  }
}

mkdirSync(outputDirectory, { recursive: true });

for (const target of targets) {
  runBuild(target);
}

console.info("完成，注入脚本已输出到 assets/plugin-api。");
