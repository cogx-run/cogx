// 样式守卫：防止宿主 UI 重新写死调色板类名、过期变量或遗漏默认基调变量。

import { describe, expect, test } from "bun:test";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const SRC_ROOT = join(import.meta.dir);
const UI_COMPONENTS = join(SRC_ROOT, "components", "ui");
const FORBIDDEN_PALETTE =
  /(?:^|[\s"'`])(?:hover:|focus:|disabled:|active:|group-hover:|dark:)?(?:bg|text|border|ring|divide|placeholder)-(?:slate|sky|rose|amber|emerald|green|red|blue|yellow|orange|cyan|purple|indigo|violet|gray|zinc|neutral|stone)(?:-\d+)?\b/;
const FORBIDDEN_TOKENS = [
  "--success",
  "--warning-subtle",
  "--info-foreground",
  "--destructive-foreground",
  "--overlay",
  "--scrollbar-track",
  "--selection-background",
];
const REQUIRED_PUBLIC_VARIABLES = [
  "background",
  "foreground",
  "card",
  "card-foreground",
  "popover",
  "popover-foreground",
  "primary",
  "primary-foreground",
  "secondary",
  "secondary-foreground",
  "muted",
  "muted-foreground",
  "accent",
  "accent-foreground",
  "destructive",
  "border",
  "input",
  "ring",
  "chart-1",
  "chart-2",
  "chart-3",
  "chart-4",
  "chart-5",
  "sidebar",
  "sidebar-foreground",
  "sidebar-primary",
  "sidebar-primary-foreground",
  "sidebar-accent",
  "sidebar-accent-foreground",
  "sidebar-border",
  "sidebar-ring",
  "radius",
  "radius-sm",
  "radius-md",
  "radius-lg",
  "font-sans",
  "font-mono",
  "font-weight-normal",
  "font-weight-medium",
  "font-weight-semibold",
  "font-size-xs",
  "line-height-xs",
  "font-size-sm",
  "line-height-sm",
  "font-size-base",
  "line-height-base",
  "font-size-lg",
  "line-height-lg",
  "font-size-xl",
  "line-height-xl",
  "font-size-2xl",
  "line-height-2xl",
  "spacing-2xs",
  "spacing-xs",
  "spacing-sm",
  "spacing-md",
  "spacing-lg",
  "spacing-xl",
  "spacing-2xl",
  "spacing-3xl",
  "spacing-4xl",
];

function collectSourceFiles(
  directory: string,
  output: string[],
  includeUiComponents = false,
): void {
  for (const name of readdirSync(directory)) {
    const path = join(directory, name);
    if (statSync(path).isDirectory()) {
      if (path === UI_COMPONENTS && !includeUiComponents) {
        continue;
      }
      collectSourceFiles(path, output, includeUiComponents);
      continue;
    }
    if (!name.endsWith(".vue") && !name.endsWith(".ts")) {
      continue;
    }
    if (name.endsWith(".test.ts") || name.endsWith("style-guard.test.ts")) {
      continue;
    }
    output.push(path);
  }
}

describe("宿主 UI 样式守卫", () => {
  test("业务源码不写死调色板类名与过期变量", () => {
    const files: string[] = [];
    collectSourceFiles(SRC_ROOT, files);
    const failures: string[] = [];
    for (const file of files) {
      const text = readFileSync(file, "utf8");
      const lines = text.split("\n");
      for (let index = 0; index < lines.length; index += 1) {
        const line = lines[index] ?? "";
        if (FORBIDDEN_PALETTE.test(line)) {
          failures.push(`${file}:${index + 1} 调色板硬编码：${line.trim()}`);
        }
        for (const token of FORBIDDEN_TOKENS) {
          if (
            line.includes(token) &&
            !line.trim().startsWith("//") &&
            !line.trim().startsWith("*")
          ) {
            failures.push(`${file}:${index + 1} 过期变量 ${token}`);
          }
        }
      }
    }
    expect(failures).toEqual([]);
  });

  test("默认基调与 Tailwind 映射覆盖全部公开变量", () => {
    const defaultTone = readFileSync(
      join(SRC_ROOT, "..", "..", "..", "assets", "themes", "cogx-base.css"),
      "utf8",
    );
    const globals = readFileSync(join(SRC_ROOT, "style", "globals.css"), "utf8");
    for (const name of REQUIRED_PUBLIC_VARIABLES) {
      expect(defaultTone).toContain(`--${name}:`);
    }
    expect(defaultTone).toContain("@layer base{");
    expect(defaultTone).toContain("box-sizing:border-box");
    expect(defaultTone).toContain("button,input,select,textarea{font:inherit;color:inherit}");
    expect(defaultTone).not.toContain("appearance:none");
    expect(defaultTone).not.toContain("fieldset{");
    expect(defaultTone).not.toContain("border-collapse");
    expect(defaultTone).not.toContain("user-select:none");
    expect(defaultTone).not.toContain(".cogx-selectable");
    expect(globals).toContain("user-select: none");
    expect(globals).toContain(".cogx-selectable");
    expect(defaultTone).toContain("::selection{background:var(--primary)");
    expect(defaultTone).toContain(
      "::-webkit-scrollbar{width:10px;height:10px;background:transparent}",
    );
    expect(defaultTone).toContain("::-webkit-scrollbar-thumb{");
    expect(defaultTone).toContain("border:3px solid transparent");
    expect(defaultTone).toContain("border-radius:9999px");
    expect(defaultTone).toContain("background-clip:padding-box");
    expect(defaultTone).not.toContain("::-webkit-scrollbar-thumb:vertical");
    expect(defaultTone).not.toContain("::-webkit-scrollbar-thumb:horizontal");
    expect(defaultTone).toContain("scrollbar-gutter:stable");
    expect(defaultTone).toContain("scrollbar-gutter:stable both-edges");
    expect(defaultTone).toContain("backdrop-filter:blur(10px)");
    expect(defaultTone).toContain("::-webkit-scrollbar-thumb:hover{border-width:2px}");
    expect(defaultTone).toContain(".cogx-hover{");
    expect(defaultTone).toContain(".cogx-hover--subtle{");
    expect(defaultTone).toContain(".cogx-highlight{");
    expect(defaultTone).toContain("outline:2px solid var(--cogx-highlight-color)");
    expect(defaultTone).toContain(".cogx-scroll-area{");
    expect(globals).toContain("@layer components {");
    expect(globals).not.toContain("@custom-variant dark");
    for (const name of [
      "background",
      "foreground",
      "card",
      "popover",
      "primary",
      "secondary",
      "muted",
      "accent",
      "destructive",
      "border",
      "input",
      "ring",
      "sidebar",
      "chart-1",
    ]) {
      expect(globals).toContain(`--color-${name}: var(--${name})`);
    }
    for (const size of ["xs", "sm", "base", "lg", "xl", "2xl"]) {
      expect(globals).toContain(`--text-${size}: var(--font-size-${size})`);
      expect(globals).toContain(`--text-${size}--line-height: var(--line-height-${size})`);
    }
  });

  test("Checkbox 只使用 model-value 受控绑定", () => {
    const files: string[] = [];
    collectSourceFiles(SRC_ROOT, files);
    const failures: string[] = [];
    for (const file of files) {
      if (!file.endsWith(".vue")) {
        continue;
      }
      const text = readFileSync(file, "utf8");
      for (const match of text.matchAll(/<Checkbox\b[\s\S]*?\/?>/g)) {
        const tag = match[0];
        // Reka UI 的 CheckboxRoot 只认 modelValue / update:modelValue，checked 与 update:checked 会被静默忽略。
        if (/[\s:@](?:checked|update:checked)=/.test(tag)) {
          failures.push(
            `${file}: Checkbox 不支持 checked，请改用 :model-value / @update:model-value`,
          );
        }
      }
    }
    expect(failures).toEqual([]);
  });

  test("宿主 UI 不使用 dark: 变体", () => {
    const files: string[] = [];
    collectSourceFiles(SRC_ROOT, files, true);
    const failures: string[] = [];
    for (const file of files) {
      const lines = readFileSync(file, "utf8").split("\n");
      for (let index = 0; index < lines.length; index += 1) {
        const line = lines[index] ?? "";
        const trimmed = line.trim();
        if (trimmed.startsWith("//") || trimmed.startsWith("*")) {
          continue;
        }
        if (/\bdark:/.test(line)) {
          failures.push(`${file}:${index + 1} dark 变体：${trimmed}`);
        }
      }
    }
    expect(failures).toEqual([]);
  });
});
