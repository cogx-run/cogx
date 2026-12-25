/**
 * 构建 @cogx/origin-themes：一次生成 16 套内置主题与默认基调 CSS。
 * 运行：bun run --filter @cogx/origin-themes build（--check 只校验不写入）。
 */

import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { BASE_NON_COLOR_TOKENS } from "./base-tokens.js";
import {
  COLOR_VARIABLE_ORDER,
  NEUTRAL_PALETTE,
  RAINBOW_PALETTES,
  buildRainbowDarkColors,
  buildRainbowLightColors,
} from "./palettes.js";

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const packageRoot = resolve(scriptDirectory, "..");
const repoRoot = resolve(packageRoot, "..", "..");
const themesRoot = join(repoRoot, "assets", "themes");
const defaultToneAssetPath = join(themesRoot, "default-tone.css");
const defaultToneUiPath = join(
  repoRoot,
  "frontend",
  "ui-origin",
  "src",
  "style",
  "default-tone.css",
);
const checkOnly = process.argv.includes("--check");

// 解析 sRGB 十六进制颜色为 0–255 三元组。
function parseHex(hex) {
  const normalized = hex.replace("#", "");
  const value =
    normalized.length === 3
      ? normalized
          .split("")
          .map((part) => part + part)
          .join("")
      : normalized;
  return [
    Number.parseInt(value.slice(0, 2), 16),
    Number.parseInt(value.slice(2, 4), 16),
    Number.parseInt(value.slice(4, 6), 16),
  ];
}

// 计算相对亮度，用于 WCAG 对比度校验。
function relativeLuminance(hex) {
  const channels = parseHex(hex).map((channel) => {
    const value = channel / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
}

// 计算两色对比度，返回较大值除以较小值。
function contrastRatio(foreground, background) {
  const left = relativeLuminance(foreground);
  const right = relativeLuminance(background);
  const lighter = Math.max(left, right);
  const darker = Math.min(left, right);
  return (lighter + 0.05) / (darker + 0.05);
}

// 校验关键文本组合达到 WCAG AA（4.5:1），不合格直接终止生成。
function assertContrast(themeId, colors) {
  const pairs = [
    ["foreground", "background", 4.5],
    ["card-foreground", "card", 4.5],
    ["popover-foreground", "popover", 4.5],
    ["primary-foreground", "primary", 4.5],
    ["secondary-foreground", "secondary", 4.5],
    ["accent-foreground", "accent", 4.5],
    ["muted-foreground", "background", 4.5],
    ["destructive", "background", 4.5],
    ["sidebar-foreground", "sidebar", 4.5],
    ["sidebar-primary-foreground", "sidebar-primary", 4.5],
    ["sidebar-accent-foreground", "sidebar-accent", 4.5],
  ];
  for (const [foregroundKey, backgroundKey, minimum] of pairs) {
    const ratio = contrastRatio(colors[foregroundKey], colors[backgroundKey]);
    if (ratio < minimum) {
      throw new Error(
        `${themeId} 对比度不足：${foregroundKey}/${backgroundKey} = ${ratio.toFixed(2)} < ${minimum}`,
      );
    }
  }
}

// 生成一组颜色变量的紧凑 CSS 声明文本。
function renderColorDeclarations(colors) {
  const parts = [];
  for (const key of COLOR_VARIABLE_ORDER) {
    const value = colors[key];
    if (typeof value !== "string") {
      throw new Error(`主题缺少颜色变量：${key}`);
    }
    parts.push(`--${key}:${value}`);
  }
  return parts.join(";");
}

// 生成默认基调 CSS：完整视觉变量，供宿主 UI 与一般插件页共同使用。
export function buildDefaultToneCss() {
  const colorPart = renderColorDeclarations(NEUTRAL_PALETTE.light);
  const basePart = BASE_NON_COLOR_TOKENS.map(([key, value]) => `--${key}:${value}`).join(";");
  return `:root{${colorPart};color-scheme:light;${basePart}}\n`;
}

// 生成单套主题的 common.css：只覆盖颜色变量，暗色补 color-scheme。
export function buildThemeCss(colors, mode) {
  const scheme = mode === "dark" ? ";color-scheme:dark" : ";color-scheme:light";
  return `:root{${renderColorDeclarations(colors)}${scheme}}\n`;
}

// 构造全部主题清单：neutral 亮暗 + 彩虹 7 色 × 亮暗。
export function buildThemeEntries() {
  const entries = [];
  entries.push({
    themeId: "built-in.origin-light",
    title: NEUTRAL_PALETTE.lightTitle,
    description: NEUTRAL_PALETTE.lightDescription,
    keywords: ["built-in", "origin", "neutral", "light"],
    colors: NEUTRAL_PALETTE.light,
    mode: "light",
  });
  entries.push({
    themeId: "built-in.origin-dark",
    title: NEUTRAL_PALETTE.darkTitle,
    description: NEUTRAL_PALETTE.darkDescription,
    keywords: ["built-in", "origin", "neutral", "dark"],
    colors: NEUTRAL_PALETTE.dark,
    mode: "dark",
  });
  for (const palette of RAINBOW_PALETTES) {
    entries.push({
      themeId: `built-in.origin-${palette.key}-light`,
      title: palette.lightTitle,
      description: palette.lightDescription,
      keywords: ["built-in", "origin", palette.key, "light"],
      colors: buildRainbowLightColors(palette.scale),
      mode: "light",
    });
    entries.push({
      themeId: `built-in.origin-${palette.key}-dark`,
      title: palette.darkTitle,
      description: palette.darkDescription,
      keywords: ["built-in", "origin", palette.key, "dark"],
      colors: buildRainbowDarkColors(palette.scale),
      mode: "dark",
    });
  }
  for (const entry of entries) {
    assertContrast(entry.themeId, entry.colors);
  }
  return entries;
}

// 生成主题 meta.json 文本。
function buildThemeMeta(entry) {
  const meta = {
    title: entry.title,
    version: "0.1.0",
    author: "CogX",
    description: entry.description,
    keywords: entry.keywords,
    ui: ["built-in.origin"],
    style: { common: ["./common.css"] },
  };
  return `${JSON.stringify(meta, null, 2)}\n`;
}

// 写入或校验一个目标文件；--check 模式下发现不一致直接抛错。
function syncFile(path, content) {
  const normalized = content.replaceAll("\r\n", "\n");
  if (checkOnly) {
    if (!existsSync(path)) {
      throw new Error(`缺少生成文件：${path}`);
    }
    const current = readFileSync(path, "utf8").replaceAll("\r\n", "\n");
    if (current !== normalized) {
      throw new Error(`生成物已过期，请运行 bun run themes:build：${path}`);
    }
    return;
  }
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, normalized, "utf8");
}

// 清理不再属于内置主题的旧目录（例如 origin-sujianbai）。
function removeStaleThemes(expectedDirectories) {
  if (checkOnly || !existsSync(themesRoot)) {
    return;
  }
  for (const name of readdirSync(themesRoot, { withFileTypes: true })) {
    if (!name.isDirectory() || !name.name.startsWith("built-in.")) {
      continue;
    }
    if (!expectedDirectories.has(name.name)) {
      rmSync(join(themesRoot, name.name), { recursive: true, force: true });
    }
  }
}

function main() {
  const entries = buildThemeEntries();
  const defaultTone = buildDefaultToneCss();
  const expectedDirectories = new Set();

  for (const entry of entries) {
    const directory = join(themesRoot, entry.themeId);
    expectedDirectories.add(entry.themeId);
    syncFile(join(directory, "meta.json"), buildThemeMeta(entry));
    syncFile(join(directory, "common.css"), buildThemeCss(entry.colors, entry.mode));
  }
  syncFile(defaultToneAssetPath, defaultTone);
  syncFile(defaultToneUiPath, defaultTone);
  removeStaleThemes(expectedDirectories);
  const mode = checkOnly ? "校验通过" : "生成完成";
  console.info(`[origin-themes] ${mode}：${entries.length} 套主题 → assets/themes/`);
}

main();
