// 插件引导数据解析与实例/元数据快照映射：纯逻辑，不依赖页面 DOM。
// 引导数据由宿主按契约注入，只校验连接与身份关键字段；元数据、授权与配置默认值全部由 Rust 负责。

import type { PluginBootstrap } from "@cogx/shared/types/PluginBootstrap";
import type { PluginMeta } from "@cogx/shared/types/PluginMeta";
import { parseUiLanguage } from "@cogx/shared/language";
import { isPluginMode } from "@cogx/shared/plugin-mode";
import { isAuthRecord } from "@src/auth";
import type { CogxAuth } from "@src/auth";
import { isRecord } from "@src/guards";
import type { CogxInstance, CogxMeta, UiLanguage } from "@src/public-types";

export type { CogxInstance, CogxMeta };

// 判断值是否为非空字符串。
function isNonEmptyString(value: unknown): value is string {
  return typeof value === "string" && value.length > 0;
}

// 解析并校验服务端注入的引导数据：关键字段缺失或类型不符返回 null。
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
  if (!isPluginMode(mode)) {
    return null;
  }
  const meta = parsed["meta"];
  const auth = parsed["auth"];
  const config = parsed["config"];
  const navbarEnabled = parsed["navbar_enabled"];
  const developerMode = parsed["developer_mode"];
  if (!isRecord(meta) || !isAuthRecord(auth) || !isRecord(config)) {
    return null;
  }
  if (typeof navbarEnabled !== "boolean") {
    return null;
  }
  if (typeof developerMode !== "boolean") {
    return null;
  }
  const language = parseUiLanguage(parsed["language"]);
  if (language === null) {
    return null;
  }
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
    meta: meta as unknown as PluginMeta,
    language,
    auth,
    config: config as PluginBootstrap["config"],
    navbar_enabled: navbarEnabled,
    developer_mode: developerMode,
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
      titlebar: meta.solo.titlebar,
      resizable: meta.solo.resizable,
      transparent: meta.solo.transparent,
    }),
    weblet:
      meta.weblet === null
        ? null
        : Object.freeze({
            url: meta.weblet.url,
            userAgent: meta.weblet.user_agent,
            openExternal: Object.freeze([...meta.weblet.open_external]),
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
    shortcuts: Object.freeze(
      (Array.isArray(meta.shortcuts) ? meta.shortcuts : []).map((item) =>
        Object.freeze({
          id: item.id,
          title: item.title,
          scope: item.scope === "global" ? "global" : "plugin",
          default: item.default ?? null,
        }),
      ),
    ),
  };
}
