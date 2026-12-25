// 插件引导数据解析与实例/元数据快照映射：纯逻辑，不依赖页面 DOM。
// wire 结构以 Rust 契约生成的 PluginBootstrap 为准，这里只做最小结构校验，不重复默认规则。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { PluginBootstrap } from "@cogx/shared/types/PluginBootstrap";
import type { PluginMeta } from "@cogx/shared/types/PluginMeta";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { parseUiLanguage } from "@cogx/shared/language";
import type { CogxAuth } from "@src/auth";
import { toCogxAuth } from "@src/auth";

/// window.cogx.instance 的只读实例上下文：身份字段固定，语言与授权随事件实时更新。
export interface CogxInstance {
  readonly workspaceId: string;
  readonly pluginId: string;
  readonly source: string;
  readonly pluginName: string;
  readonly mode: string;
  readonly language: UiLanguage;
  readonly auth: CogxAuth;
}

/// window.cogx.meta 的合并降级元数据。
export interface CogxMeta {
  title: string;
  description: string;
  version: string;
  keywords: readonly string[];
  author: string;
  icon: string | null;
  defaultMode: string;
  navbar: boolean;
  solo: {
    width: number;
    height: number;
    minWidth: number;
    minHeight: number;
    frame: boolean;
    transparent: boolean;
  };
  weblet: {
    url: string;
    userAgent: string | null;
    stayInWindow: readonly string[];
  } | null;
  permissions: {
    network: ReadonlyArray<{ host: string; reason: string | null }>;
    workspace: ReadonlyArray<{ access: string; reason: string | null }>;
    csp: {
      readonly static: { readonly reason: string | null } | null;
    };
  };
  config: Record<string, unknown>;
}

// 判断值是否为普通对象，用于解析不受信任的引导数据。
function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// 判断值是否为非空字符串。
function isNonEmptyString(value: unknown): value is string {
  return typeof value === "string" && value !== "";
}

// 判断值是否为字符串数组。
function isStringArray(value: unknown): value is string[] {
  if (!Array.isArray(value)) {
    return false;
  }
  for (const item of value) {
    if (typeof item !== "string") {
      return false;
    }
  }
  return true;
}

// 判断可选字段是否为字符串或 null。
function isNullableString(value: unknown): value is string | null {
  return value === null || typeof value === "string";
}

// 校验权限声明列表：每项含指定键字符串与可选 reason。
function isPermissionList(value: unknown, key: string): boolean {
  if (!Array.isArray(value)) {
    return false;
  }
  for (const item of value) {
    if (!isRecord(item)) {
      return false;
    }
    if (typeof item[key] !== "string") {
      return false;
    }
    if (!isNullableString(item["reason"])) {
      return false;
    }
  }
  return true;
}

// 解析引导数据里的授权记录；缺失或异常时回落默认未授权记录。
function parseAuthRecord(value: unknown): AuthRecord {
  const auth = toCogxAuth(value);
  return {
    network: [...auth.network],
    workspace: { read: [...auth.workspace.read], write: [...auth.workspace.write] },
    csp: { static: auth.csp.static },
    quota_mb: auth.quotaMb,
  };
}

// 校验插件元数据的最小结构；默认值由宿主扫描合并逻辑负责。
function isPluginMeta(value: unknown): value is PluginMeta {
  if (!isRecord(value)) {
    return false;
  }
  if (typeof value["title"] !== "string") {
    return false;
  }
  if (typeof value["description"] !== "string") {
    return false;
  }
  if (typeof value["version"] !== "string") {
    return false;
  }
  if (!isStringArray(value["keywords"])) {
    return false;
  }
  if (!isNullableString(value["icon"])) {
    return false;
  }
  const defaultMode = value["default_mode"];
  if (defaultMode !== "dock" && defaultMode !== "solo") {
    return false;
  }
  if (typeof value["navbar"] !== "boolean") {
    return false;
  }
  const solo = value["solo"];
  if (!isRecord(solo)) {
    return false;
  }
  if (
    typeof solo["width"] !== "number" ||
    typeof solo["height"] !== "number" ||
    typeof solo["min_width"] !== "number" ||
    typeof solo["min_height"] !== "number"
  ) {
    return false;
  }
  if (typeof solo["frame"] !== "boolean" || typeof solo["transparent"] !== "boolean") {
    return false;
  }
  const weblet = value["weblet"];
  if (weblet !== null) {
    if (!isRecord(weblet)) {
      return false;
    }
    if (typeof weblet["url"] !== "string") {
      return false;
    }
    if (!isNullableString(weblet["user_agent"])) {
      return false;
    }
    if (!isStringArray(weblet["stay_in_window"])) {
      return false;
    }
  }
  const permissions = value["permissions"];
  if (!isRecord(permissions)) {
    return false;
  }
  if (!isPermissionList(permissions["network"], "host")) {
    return false;
  }
  if (!isPermissionList(permissions["workspace"], "access")) {
    return false;
  }
  const csp = permissions["csp"];
  if (!isRecord(csp)) {
    return false;
  }
  const staticCsp = csp["static"];
  if (staticCsp !== null) {
    if (!isRecord(staticCsp) || !isNullableString(staticCsp["reason"])) {
      return false;
    }
  }
  return isRecord(value["config"]);
}

// 解析并校验服务端注入的引导数据；角色不符或结构异常一律返回 null。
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
  const meta = parsed["meta"];
  if (!isPluginMeta(meta)) {
    return null;
  }
  const language = parseUiLanguage(parsed["language"]);
  const auth = parseAuthRecord(parsed["auth"]);
  const configValue = parsed["config"];
  const config: Record<string, JsonValue> =
    typeof configValue === "object" && configValue !== null && !Array.isArray(configValue)
      ? (configValue as Record<string, JsonValue>)
      : {};
  const navbarEnabled = parsed["navbar_enabled"];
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
    meta,
    language,
    auth,
    config,
    navbar_enabled: typeof navbarEnabled === "boolean" ? navbarEnabled : false,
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
