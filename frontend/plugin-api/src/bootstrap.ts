// 插件引导数据解析与实例/元数据快照映射：纯逻辑，不依赖页面 DOM。
// 引导数据来自宿主注入，只校验关键连接与身份字段；元数据/授权/配置按字段容错归一化，避免单个字段异常禁用整个 API。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { CspPermissions } from "@cogx/shared/types/CspPermissions";
import type { NetworkPermission } from "@cogx/shared/types/NetworkPermission";
import type { PluginBootstrap } from "@cogx/shared/types/PluginBootstrap";
import type { PluginMeta } from "@cogx/shared/types/PluginMeta";
import type { WorkspacePermission } from "@cogx/shared/types/WorkspacePermission";
import { parseUiLanguage } from "@cogx/shared/language";
import { normalizeAuthRecord } from "@src/auth";
import type { CogxAuth } from "@src/auth";
import { normalizeConfigRecord } from "@src/config";
import type { CogxInstance, CogxMeta, UiLanguage } from "@src/public-types";

export type { CogxInstance, CogxMeta };

// 判断值是否为普通对象。
function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// 判断值是否为非空字符串。
function isNonEmptyString(value: unknown): value is string {
  return typeof value === "string" && value.length > 0;
}

// 提取字符串数组，忽略非字符串项。
function toStringArray(value: unknown): string[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const result: string[] = [];
  for (const item of value) {
    if (typeof item === "string") {
      result.push(item);
    }
  }
  return result;
}

// 提取有限数字；非法值回落默认数字。
function finiteNumberOr(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : fallback;
}

// 归一化网络权限申请列表，丢弃缺少 host 的项。
function normalizeNetworkPermissions(value: unknown): NetworkPermission[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const result: NetworkPermission[] = [];
  for (const item of value) {
    if (!isRecord(item) || typeof item["host"] !== "string") {
      continue;
    }
    result.push({
      host: item["host"],
      reason: typeof item["reason"] === "string" ? item["reason"] : null,
    });
  }
  return result;
}

// 归一化工作区权限申请列表，丢弃缺少 access 的项。
function normalizeWorkspacePermissions(value: unknown): WorkspacePermission[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const result: WorkspacePermission[] = [];
  for (const item of value) {
    if (!isRecord(item) || typeof item["access"] !== "string") {
      continue;
    }
    result.push({
      access: item["access"],
      reason: typeof item["reason"] === "string" ? item["reason"] : null,
    });
  }
  return result;
}

// 归一化 CSP 放宽项申请：只有合法对象才保留，否则为 null。
function normalizeCspPermissions(value: unknown): CspPermissions {
  if (!isRecord(value)) {
    return { static: null };
  }
  const staticValue = value["static"];
  if (!isRecord(staticValue)) {
    return { static: null };
  }
  return {
    static: {
      reason: typeof staticValue["reason"] === "string" ? staticValue["reason"] : null,
    },
  };
}

// 归一化 Weblet 声明：缺少有效 url 时视为普通插件。
function normalizeWebletMeta(value: unknown): PluginMeta["weblet"] {
  if (!isRecord(value) || !isNonEmptyString(value["url"])) {
    return null;
  }
  return {
    url: value["url"],
    user_agent: typeof value["user_agent"] === "string" ? value["user_agent"] : null,
    stay_in_window: toStringArray(value["stay_in_window"]),
  };
}

// 归一化插件元数据：逐字段回退默认值，不因单个字段异常拒绝引导数据。
export function normalizePluginMeta(value: unknown): PluginMeta {
  const record = isRecord(value) ? value : {};
  const solo = isRecord(record["solo"]) ? record["solo"] : {};
  const permissions = isRecord(record["permissions"]) ? record["permissions"] : {};
  return {
    title: typeof record["title"] === "string" ? record["title"] : "",
    description: typeof record["description"] === "string" ? record["description"] : "",
    version: typeof record["version"] === "string" ? record["version"] : "0.0.0",
    keywords: toStringArray(record["keywords"]),
    author: typeof record["author"] === "string" ? record["author"] : "",
    icon: typeof record["icon"] === "string" ? record["icon"] : null,
    default_mode: record["default_mode"] === "solo" ? "solo" : "dock",
    navbar: record["navbar"] === true,
    solo: {
      width: finiteNumberOr(solo["width"], 360),
      height: finiteNumberOr(solo["height"], 480),
      min_width: finiteNumberOr(solo["min_width"], 200),
      min_height: finiteNumberOr(solo["min_height"], 200),
      frame: solo["frame"] === true,
      transparent: solo["transparent"] === true,
    },
    weblet: normalizeWebletMeta(record["weblet"]),
    permissions: {
      network: normalizeNetworkPermissions(permissions["network"]),
      workspace: normalizeWorkspacePermissions(permissions["workspace"]),
      csp: normalizeCspPermissions(permissions["csp"]),
    },
    config: isRecord(record["config"]) ? record["config"] : {},
  };
}

// 解析并校验服务端注入的引导数据；关键字段异常返回 null，其余字段容错归一化。
export function parsePluginBootstrap(raw: string): PluginBootstrap | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!isRecord(parsed)) {
    return null;
  }
  if (parsed["role"] !== "plugin") {
    return null;
  }
  const transport = parsed["transport"];
  if (transport !== "ws" && transport !== "ipc") {
    return null;
  }
  const token = parsed["token"];
  if (typeof token !== "string") {
    return null;
  }
  if (transport === "ws" && token.length === 0) {
    return null;
  }
  if (transport === "ipc" && token.length !== 0) {
    return null;
  }
  const rawWsUrl = parsed["ws_url"];
  let wsUrl: string | null = null;
  if (transport === "ws") {
    if (!isNonEmptyString(rawWsUrl)) {
      return null;
    }
    wsUrl = rawWsUrl;
  } else if (rawWsUrl !== null && rawWsUrl !== undefined && typeof rawWsUrl !== "string") {
    return null;
  }
  const instance = parsed["instance"];
  if (!isRecord(instance)) {
    return null;
  }
  const workspaceId = instance["workspace_id"];
  const pluginId = instance["plugin_id"];
  const source = instance["source"];
  const pluginName = instance["plugin_name"];
  const mode = instance["mode"];
  if (
    !isNonEmptyString(workspaceId) ||
    !isNonEmptyString(pluginId) ||
    !isNonEmptyString(source) ||
    !isNonEmptyString(pluginName)
  ) {
    return null;
  }
  if (mode !== "dock" && mode !== "solo") {
    return null;
  }
  const language: UiLanguage = parseUiLanguage(parsed["language"]) ?? "zh-cn";
  const auth: AuthRecord = normalizeAuthRecord(parsed["auth"]);
  return {
    role: "plugin",
    transport,
    token,
    ws_url: wsUrl,
    instance: {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      source,
      plugin_name: pluginName,
      mode,
    },
    meta: normalizePluginMeta(parsed["meta"]),
    language,
    auth,
    config: normalizeConfigRecord(parsed["config"]),
    navbar_enabled:
      typeof parsed["navbar_enabled"] === "boolean" ? parsed["navbar_enabled"] : false,
  };
}

// 映射为 window.cogx.instance 的公开上下文；language/auth 用 getter 保持实时读取。
export function toCogxInstance(
  bootstrap: PluginBootstrap,
  getLanguage: () => UiLanguage,
  getAuth: () => CogxAuth,
): CogxInstance {
  return Object.freeze({
    workspaceId: bootstrap.instance.workspace_id,
    pluginId: bootstrap.instance.plugin_id,
    source: bootstrap.instance.source,
    pluginName: bootstrap.instance.plugin_name,
    mode: bootstrap.instance.mode,
    get language(): UiLanguage {
      return getLanguage();
    },
    get auth(): CogxAuth {
      return getAuth();
    },
  });
}

// 映射为 window.cogx.meta 的只读快照，同样使用 camelCase。
export function toCogxMeta(bootstrap: PluginBootstrap): CogxMeta {
  const meta = bootstrap.meta;
  return {
    title: meta.title,
    description: meta.description,
    version: meta.version,
    keywords: Object.freeze([...meta.keywords]),
    author: meta.author,
    icon: meta.icon,
    defaultMode: meta.default_mode,
    navbar: meta.navbar,
    solo: Object.freeze({
      width: meta.solo.width,
      height: meta.solo.height,
      minWidth: meta.solo.min_width,
      minHeight: meta.solo.min_height,
      frame: meta.solo.frame,
      transparent: meta.solo.transparent,
    }),
    weblet:
      meta.weblet === null
        ? null
        : Object.freeze({
            url: meta.weblet.url,
            userAgent: meta.weblet.user_agent,
            stayInWindow: Object.freeze([...meta.weblet.stay_in_window]),
          }),
    permissions: Object.freeze({
      network: Object.freeze(meta.permissions.network.map((item) => ({ ...item }))),
      workspace: Object.freeze(meta.permissions.workspace.map((item) => ({ ...item }))),
      csp: Object.freeze({
        static:
          meta.permissions.csp.static === null
            ? null
            : Object.freeze({ reason: meta.permissions.csp.static.reason }),
      }),
    }),
    config: { ...meta.config },
  };
}
