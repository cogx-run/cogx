// 插件与来源的展示名辅助：界面只显示 title 或可读来源名，完整 plugin_id 仅用于标识、存储与详情复制。
// 来源标识属于身份，不截断、不改写；展示名不会进入任何接口参数或存储键。

import { t } from "@src/i18n";

// 保留来源标识到多语言字典的映射。
const RESERVED_SOURCE_KEYS: Record<string, string> = {
  "built-in": "sources.builtIn",
  official: "sources.official",
  steam: "sources.steam",
  "cogx-run": "sources.cogxRun",
  local: "sources.local",
};

/// 取插件标识中的插件名（短暂标识，例如 `local.my-tool` → `my-tool`）。
export function pluginShortName(pluginId: string): string {
  const index = pluginId.indexOf(".");
  if (index <= 0 || index + 1 >= pluginId.length) {
    return pluginId;
  }
  return pluginId.slice(index + 1);
}

/// 取插件标识中的来源部分（第一个点前）；解析失败时回退原串。
export function pluginSource(pluginId: string): string {
  const index = pluginId.indexOf(".");
  if (index <= 0) {
    return pluginId;
  }
  return pluginId.slice(0, index);
}

/// 把来源标识转为可读来源名：保留来源走字典，挂载源/网络源显示类型名，其余原样兜底。
export function sourceDisplayName(source: string): string {
  const key = RESERVED_SOURCE_KEYS[source];
  if (key !== undefined) {
    return t(key);
  }
  if (source.startsWith("mount-")) {
    return t("sources.mount");
  }
  if (source.startsWith("github-")) {
    return t("sources.github");
  }
  if (source.startsWith("net-")) {
    return t("sources.network");
  }
  return source;
}

/// 插件展示名：优先 meta.title，缺失回退插件名（目录名，本身较短）。
export function pluginDisplayName(plugin: { title?: string; plugin_id: string }): string {
  const title = plugin.title?.trim() ?? "";
  if (title.length > 0) {
    return title;
  }
  return pluginShortName(plugin.plugin_id);
}

/// 插件所属来源的展示名。
export function pluginSourceDisplayName(plugin: { plugin_id: string }): string {
  return sourceDisplayName(pluginSource(plugin.plugin_id));
}

/// 详情/复制入口使用的完整插件标识（不做展示截断）。
export function fullPluginId(plugin: { plugin_id: string }): string {
  return plugin.plugin_id;
}
