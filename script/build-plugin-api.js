/**
 * 构建 plugin-api 两份注入脚本，输出到仓库根 assets/plugin-api。
 * 顺序：plugin-api-http.min.js → plugin-api-ipc.min.js。
 *
 * 运行：bun run plugin-api:build（或 bun script/build-plugin-api.js）
 */

import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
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

// 从自包含公共类型入口生成 cogx.d.ts，供插件开发者与 IDE 引用。
function buildDeclarationFile() {
  const tempDirectory = mkdtempSync(join(tmpdir(), "cogx-plugin-api-types-"));
  const display = "bunx tsc src/public-types.ts --declaration --emitDeclarationOnly";
  console.info(`> ${display}`);
  try {
    const result = spawnSync(
      "bunx",
      [
        "tsc",
        "src/public-types.ts",
        "--ignoreConfig",
        "--declaration",
        "--emitDeclarationOnly",
        "--outDir",
        tempDirectory,
        "--target",
        "ES2023",
        "--module",
        "ESNext",
        "--moduleResolution",
        "bundler",
        "--lib",
        "ES2023,DOM",
        "--strict",
        "--skipLibCheck",
      ],
      { cwd: packageDirectory, stdio: "inherit" },
    );
    if (result.error) {
      throw result.error;
    }
    if (result.status !== 0) {
      throw new Error(`类型声明生成失败（退出码 ${result.status}）：${display}`);
    }
    const declaration = readFileSync(join(tempDirectory, "public-types.d.ts"), "utf8");
    const globalDeclaration = [
      "",
      "declare global {",
      "  interface Window {",
      "    /** 插件页注入的只读 API；普通网页不存在。 */",
      "    cogx?: Cogx;",
      "  }",
      "  /** 插件页自动注入的全局只读 API。 */",
      "  const cogx: Cogx;",
      "}",
      "",
    ].join("\n");
    const header =
      "// 本文件由 script/build-plugin-api.js 从 src/public-types.ts 生成，请勿手改。\n\n";
    writeFileSync(
      join(packageDirectory, "cogx.d.ts"),
      `${header}${declaration}${globalDeclaration}`,
    );
  } finally {
    rmSync(tempDirectory, { recursive: true, force: true });
  }
}

mkdirSync(outputDirectory, { recursive: true });

for (const target of targets) {
  runBuild(target);
}
buildDeclarationFile();

console.info(
  "完成，注入脚本已输出到 assets/plugin-api，类型声明已输出到 frontend/plugin-api/cogx.d.ts。",
);
