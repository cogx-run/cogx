/**
 * 预编译步骤：同步版本号、生成全部随包资源、契约类型与注入脚本。
 * 顺序：版本同步 → i18n 共享字典 → 契约类型 typegen → 内置主题 → plugin-api → ui-origin。
 * 由 precompile 入口（dev / check / f-update / Tauri 构建钩子）共用，避免多处维护同一份步骤。
 */

import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BUN, ROOT, UI_ORIGIN_DIR } from "./env.js";
import { run } from "./run.js";

const typesDirectory = join(ROOT, "frontend", "shared", "types");
const i18nLocalesDirectory = join(ROOT, "frontend", "i18n", "locales");
const i18nOutputDirectory = join(ROOT, "assets", "i18n");
const pluginApiDirectory = join(ROOT, "frontend", "plugin-api");
const pluginApiOutputDirectory = join(ROOT, "assets", "plugin-api");
const themesBuildScript = join(ROOT, "frontend", "origin-themes", "src", "build.js");
const versionScript = join(ROOT, "script", "version.js");

// 版本同步：以根 package.json 的 version 为基准，同步到 tauri.conf.json、Cargo.toml、Cargo.lock 与 frontend 子包。
// 作为预编译第一步自动执行，手动改完根 package.json 的 version 后无需再单独跑同步命令。
export function syncVersions() {
  run(BUN, [versionScript]);
}

// 构建共享字典：把 locales 下的 JSON 压缩成单行后输出到 assets/i18n/，供 Rust 与前端内嵌。
export function buildI18n() {
  rmSync(i18nOutputDirectory, { recursive: true, force: true });
  mkdirSync(i18nOutputDirectory, { recursive: true });
  for (const name of readdirSync(i18nLocalesDirectory)) {
    if (!name.endsWith(".json")) {
      continue;
    }
    const content = readFileSync(join(i18nLocalesDirectory, name), "utf8");
    const minified = JSON.stringify(JSON.parse(content));
    writeFileSync(join(i18nOutputDirectory, name), `${minified}\n`, "utf8");
  }
}

// 契约类型生成：清空目录后运行 core 的 ts-rs 导出测试，输出到 frontend/shared/types。
export function generateTypes() {
  rmSync(typesDirectory, { recursive: true, force: true });
  mkdirSync(typesDirectory, { recursive: true });
  run("cargo", ["test", "-p", "cogx-core", "export_bindings"]);
  if (!existsSync(typesDirectory) || readdirSync(typesDirectory).length === 0) {
    throw new Error(`未生成任何类型文件：${typesDirectory}`);
  }
}

// 内置主题与基础样式：调用 origin-themes 生成器，输出 assets/themes/ 与 assets/themes/cogx-base.css。
export function buildThemes() {
  run(BUN, [themesBuildScript]);
}

// 校验内置主题与基础样式是否与生成器一致（只读）。
export function checkThemes() {
  run(BUN, [themesBuildScript, "--check"]);
}

// 从自包含公共类型入口生成 cogx.d.ts，供插件开发者与 IDE 引用。
function buildDeclarationFile() {
  const tempDirectory = mkdtempSync(join(tmpdir(), "cogx-plugin-api-types-"));
  try {
    // 宿主事件声明由 Rust 导出测试生成，先拼进声明输入，保证 `cogx.on` 能引用生成的事件映射。
    const pluginEventsPath = join(pluginApiDirectory, "src", "plugin-events.generated.d.ts");
    if (!existsSync(pluginEventsPath)) {
      throw new Error(
        `缺少插件宿主事件声明：${pluginEventsPath}；请先运行契约类型 typegen（cargo test -p cogx-core export_bindings）`,
      );
    }
    run(
      "bunx",
      [
        "tsc",
        "src/plugin-events.generated.d.ts",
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
      { cwd: pluginApiDirectory },
    );
    const pluginEventsDeclaration = readFileSync(pluginEventsPath, "utf8");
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
      "// 本文件由 script/lib/build.js 从 src/public-types.ts 与 Rust 插件事件契约生成，请勿手改。\n\n";
    const output = `${header}${pluginEventsDeclaration}\n${declaration}${globalDeclaration}`;
    // 同时写入仓库内的开发副本与随包资源副本：后者会被内嵌并在 AI 助手页提供给插件作者下载。
    writeFileSync(join(pluginApiDirectory, "cogx.d.ts"), output);
    mkdirSync(pluginApiOutputDirectory, { recursive: true });
    writeFileSync(join(pluginApiOutputDirectory, "cogx.d.ts"), output);
  } finally {
    rmSync(tempDirectory, { recursive: true, force: true });
  }
}

// 构建 plugin-api：两份注入脚本（已压缩）与类型声明。
export function buildPluginApi() {
  mkdirSync(pluginApiOutputDirectory, { recursive: true });
  const targets = [
    {
      entry: "src/entries/http.ts",
      outfile: join(pluginApiOutputDirectory, "plugin-api-http.min.js"),
    },
    {
      entry: "src/entries/ipc.ts",
      outfile: join(pluginApiOutputDirectory, "plugin-api-ipc.min.js"),
    },
  ];
  for (const target of targets) {
    run(BUN, ["build", target.entry, `--outfile=${target.outfile}`, "--format=iife", "--minify"], {
      cwd: pluginApiDirectory,
    });
  }
  buildDeclarationFile();
}

// 构建宿主界面：先类型检查，再由 Vite 输出到 assets/ui/built-in.origin/。
export function buildUiOrigin() {
  run("bunx", ["vue-tsc", "-b", "frontend/ui-origin/tsconfig.json"]);
  run(BUN, [join(ROOT, "node_modules", "vite", "bin", "vite.js"), "build"], {
    cwd: UI_ORIGIN_DIR,
  });
}

const steps = [
  { label: "版本同步（以根 package.json 为准同步各处）", action: syncVersions },
  { label: "i18n 共享字典（输出 assets/i18n）", action: buildI18n },
  { label: "契约类型 typegen（输出 frontend/shared/types）", action: generateTypes },
  { label: "内置主题与基础样式（输出 assets/themes）", action: buildThemes },
  {
    label: "plugin-api 注入脚本与类型声明（输出 assets/plugin-api 与 cogx.d.ts）",
    action: buildPluginApi,
  },
  { label: "ui-origin 宿主界面（输出 assets/ui/built-in.origin）", action: buildUiOrigin },
];

// 按顺序执行全部预编译步骤，任一步失败直接抛错。
export function buildAll() {
  for (const step of steps) {
    console.info(`\n── ${step.label} ──`);
    step.action();
  }
}
