// 文件打开规则前端辅助：后缀提取、规则查询与启动器能力匹配。

import type { FileOpenPreferences } from "@cogx/shared/types/FileOpenPreferences";
import type { FileOpenRule } from "@cogx/shared/types/FileOpenRule";
import type { LauncherView } from "@cogx/shared/types/LauncherView";

/// 固定预览后缀：与后端保持一致，始终存在且不可删除。
export const FIXED_PREVIEW_EXTENSIONS = [".html", ".htm"];

/// 判断后缀是否为固定预览后缀。
export function isFixedPreviewExtension(extension: string): boolean {
  return FIXED_PREVIEW_EXTENSIONS.includes(extension);
}

/// 从文件路径提取小写后缀（带前导点）；无后缀返回 null。
export function fileExtensionOf(path: string): string | null {
  const name = path.split("/").pop() ?? path;
  const index = name.lastIndexOf(".");
  if (index <= 0 || index === name.length - 1) {
    return null;
  }
  return name.slice(index).toLowerCase();
}

/// 在文件打开配置中查找指定后缀的规则。
export function findFileOpenRule(
  preferences: FileOpenPreferences | null,
  extension: string | null,
): FileOpenRule | null {
  if (preferences === null || extension === null) {
    return null;
  }
  for (const rule of preferences.rules) {
    if (rule.extension === extension) {
      return rule;
    }
  }
  return null;
}

/// 规范化用户输入的后缀：小写、补前导点，非法输入返回 null。
export function normalizeExtensionInput(raw: string): string | null {
  const trimmed = raw.trim().toLowerCase();
  if (trimmed.length === 0) {
    return null;
  }
  if (/[/\\\s*?]/.test(trimmed)) {
    return null;
  }
  const withDot = trimmed.startsWith(".") ? trimmed : `.${trimmed}`;
  if (withDot === "." || withDot.length > 16) {
    return null;
  }
  return withDot;
}

/// 判断启动器是否声明可打开指定后缀：`*` 表示任意文件。
export function launcherOpensExtension(launcher: LauncherView, extension: string): boolean {
  if (launcher.open_files.includes("*")) {
    return true;
  }
  return launcher.open_files.includes(extension);
}
