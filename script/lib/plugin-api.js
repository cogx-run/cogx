/**
 * plugin-api 构建步骤：构建两份注入脚本并生成类型声明。
 * 顺序：plugin-api-http.min.js → plugin-api-ipc.min.js → cogx.d.ts。
 */

import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BUN, ROOT } from "./env.js";
import { run } from "./run.js";

const packageDirectory = join(ROOT, "frontend", "plugin-api");
const outputDirectory = join(ROOT, "assets", "plugin-api");

const targets = [
  { entry: "src/entries/http.ts", outfile: join(outputDirectory, "plugin-api-http.min.js") },
  { entry: "src/entries/ipc.ts", outfile: join(outputDirectory, "plugin-api-ipc.min.js") },
  {
    entry: "src/entries/wallpaper.ts",
    outfile: join(outputDirectory, "plugin-api-wallpaper.min.js"),
  },
];

// 从自包含公共类型入口生成 cogx.d.ts，供插件开发者与 IDE 引用。
function buildDeclarationFile() {
  const tempDirectory = mkdtempSync(join(tmpdir(), "cogx-plugin-api-types-"));
  try {
    run(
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
      { cwd: packageDirectory },
    );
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
      "// 本文件由 script/lib/plugin-api.js 从 src/public-types.ts 生成，请勿手改。\n\n";
    writeFileSync(
      join(packageDirectory, "cogx.d.ts"),
      `${header}${declaration}${globalDeclaration}`,
    );
  } finally {
    rmSync(tempDirectory, { recursive: true, force: true });
  }
}

// 构建两份注入脚本并生成类型声明；任一步失败直接抛错。
export function buildPluginApi() {
  mkdirSync(outputDirectory, { recursive: true });
  for (const target of targets) {
    run(BUN, ["build", target.entry, `--outfile=${target.outfile}`, "--format=iife", "--minify"], {
      cwd: packageDirectory,
    });
  }
  buildDeclarationFile();
  console.info(
    "plugin-api 构建完成：注入脚本输出到 assets/plugin-api，类型声明输出到 frontend/plugin-api/cogx.d.ts。",
  );
}
