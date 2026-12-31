// 公开类型漂移校验：手写的 public-types.ts 必须与 Rust 契约生成的共享类型保持一致。
// 只比较字段名、错误码与语言联合成员；字段类型细节由 tsc 与使用方约束，这里拦截“加了字段忘了同步”。

import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const SHARED_DIR = join(import.meta.dir, "../../shared/types");
const PUBLIC_SOURCE = readFileSync(join(import.meta.dir, "public-types.ts"), "utf8");

// 读取共享生成类型文件。
function generated(name: string): string {
  return readFileSync(join(SHARED_DIR, `${name}.ts`), "utf8");
}

// 提取类型别名中的字符串字面量联合成员并排序。
function unionLiterals(source: string, alias: string): string[] {
  const match = source.match(new RegExp(`export type ${alias}\\s*=([\\s\\S]*?);`));
  if (match === null) {
    throw new Error(`未找到类型别名 ${alias}`);
  }
  return [...match[1].matchAll(/"([^"]+)"/g)].map((item) => item[1]).sort();
}

// 去掉注释，避免文档注释里的标点干扰成员分割。
function stripComments(source: string): string {
  return source.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");
}

// 从指定位置（必须是 `{`）开始做括号配对，返回块内文本。
function braceBlock(text: string, startIndex: number): string {
  let depth = 0;
  let begin = -1;
  for (let index = startIndex; index < text.length; index += 1) {
    const char = text[index];
    if (char === "{") {
      if (depth === 0) {
        begin = index + 1;
      }
      depth += 1;
    } else if (char === "}") {
      depth -= 1;
      if (depth === 0 && begin >= 0) {
        return text.slice(begin, index);
      }
    }
  }
  throw new Error("花括号未配对");
}

// 找到匹配 pattern 后的第一个对象块（pattern 以 `{` 结尾），返回块内文本。
function bodyAfter(source: string, pattern: RegExp): string {
  const match = pattern.exec(source);
  if (match === null) {
    throw new Error(`未找到类型声明：${String(pattern)}`);
  }
  return braceBlock(source, match.index + match[0].length - 1);
}

// 按顶层分隔符（`;` 或 `,`）拆出成员文本，忽略嵌套对象、数组、泛型与括号内的分隔符。
function topLevelMembers(body: string): string[] {
  const clean = stripComments(body);
  const members: string[] = [];
  let depth = 0;
  let current = "";
  const flush = (): void => {
    const item = current.trim();
    if (item.length > 0) {
      members.push(item);
    }
    current = "";
  };
  for (const char of clean) {
    if (char === "{" || char === "[" || char === "(" || char === "<") {
      depth += 1;
    } else if (char === "}" || char === "]" || char === ")" || char === ">") {
      depth = Math.max(0, depth - 1);
    }
    if ((char === ";" || char === ",") && depth === 0) {
      flush();
      continue;
    }
    current += char;
  }
  flush();
  return members;
}

// 取成员名：去掉 readonly，取冒号前的标识符。
function memberName(member: string): string | null {
  const match = member
    .trim()
    .replace(/^readonly\s+/, "")
    .match(/^([A-Za-z_][A-Za-z0-9_]*)\??\s*:/);
  return match === null ? null : match[1];
}

// 取对象/接口块的全部顶层字段名并排序。
function keysOf(body: string): string[] {
  const names: string[] = [];
  for (const member of topLevelMembers(body)) {
    const name = memberName(member);
    if (name !== null) {
      names.push(name);
    }
  }
  return names.sort();
}

// 取指定字段声明中的第一个对象块（用于嵌套对象、ReadonlyArray<{...}> 等写法）。
function fieldBlock(body: string, field: string): string {
  for (const member of topLevelMembers(body)) {
    if (memberName(member) !== field) {
      continue;
    }
    const braceIndex = member.indexOf("{");
    if (braceIndex < 0) {
      throw new Error(`字段 ${field} 不是对象类型`);
    }
    return braceBlock(member, braceIndex);
  }
  throw new Error(`未找到字段 ${field}`);
}

// 把 Rust 契约的 snake_case 字段名映射为插件侧 camelCase。
function snakeToCamel(name: string): string {
  return name.replace(/_([a-z0-9])/g, (_match, char: string) => char.toUpperCase());
}

// 取字段名并统一转成 camelCase 后排序。
function camelKeysOf(body: string): string[] {
  return keysOf(body).map(snakeToCamel).sort();
}

const cogxMetaBody = bodyAfter(PUBLIC_SOURCE, /export interface CogxMeta\s*\{/);
const pluginMetaBody = bodyAfter(generated("PluginMeta"), /export type PluginMeta\s*=\s*\{/);

describe("public-types.ts 与 Rust 契约漂移", () => {
  // 覆盖：错误码与界面语言联合成员与生成类型一致。
  test("ErrorCode 与 UiLanguage 与生成类型一致", () => {
    expect(unionLiterals(PUBLIC_SOURCE, "ErrorCode")).toEqual(
      unionLiterals(generated("ErrorCode"), "ErrorCode"),
    );
    expect(unionLiterals(PUBLIC_SOURCE, "UiLanguage")).toEqual(
      unionLiterals(generated("UiLanguage"), "UiLanguage"),
    );
  });

  // 覆盖：CogxMeta 顶层字段与 PluginMeta 一致（Rust 字段按 camelCase 映射）。
  test("CogxMeta 顶层字段与 PluginMeta 一致", () => {
    expect(keysOf(cogxMetaBody)).toEqual(camelKeysOf(pluginMetaBody));
  });

  // 覆盖：CogxMeta 嵌套的 solo / weblet / permissions 及权限条目字段与生成类型一致。
  test("CogxMeta 嵌套字段与生成类型一致", () => {
    expect(keysOf(fieldBlock(cogxMetaBody, "solo"))).toEqual(
      camelKeysOf(bodyAfter(generated("SoloMeta"), /export type SoloMeta\s*=\s*\{/)),
    );
    expect(keysOf(fieldBlock(cogxMetaBody, "weblet"))).toEqual(
      camelKeysOf(bodyAfter(generated("WebletMeta"), /export type WebletMeta\s*=\s*\{/)),
    );
    const cogxPermissions = fieldBlock(cogxMetaBody, "permissions");
    const pluginPermissions = bodyAfter(
      generated("PluginPermissions"),
      /export type PluginPermissions\s*=\s*\{/,
    );
    expect(keysOf(cogxPermissions)).toEqual(camelKeysOf(pluginPermissions));
    expect(keysOf(fieldBlock(cogxPermissions, "network"))).toEqual(
      camelKeysOf(
        bodyAfter(generated("NetworkPermission"), /export type NetworkPermission\s*=\s*\{/),
      ),
    );
    expect(keysOf(fieldBlock(cogxPermissions, "workspace"))).toEqual(
      camelKeysOf(
        bodyAfter(generated("WorkspacePermission"), /export type WorkspacePermission\s*=\s*\{/),
      ),
    );
    expect(keysOf(fieldBlock(fieldBlock(cogxPermissions, "csp"), "static"))).toEqual(
      camelKeysOf(bodyAfter(generated("CspPermission"), /export type CspPermission\s*=\s*\{/)),
    );
  });
});
