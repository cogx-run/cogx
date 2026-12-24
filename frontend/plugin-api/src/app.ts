// 插件窗口装配：把传输实现、引导数据与页面运行环境组装成同一套 window.cogx。
// 一般插件走 WS、Weblet 走 Tauri IPC，两边共享这里的 API 装配，业务层不感知传输差异。

import type { PluginBootstrap } from "@cogx/shared/types/PluginBootstrap";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

import { createAuthState, parseInstanceChanges } from "@src/auth";
import { toCogxInstance, toCogxMeta } from "@src/bootstrap";
import { createConfigState } from "@src/config";
import { createLanguageState } from "@src/language";
import { createEventsApi } from "@src/api/events";
import type { EventsApi } from "@src/api/events";
import { createFetch } from "@src/api/fetch";
import type { LocalFetchHandler } from "@src/api/fetch";
import { createNotifyApi } from "@src/api/notify";
import { createOpenUrlApi } from "@src/api/open-url";
import { createPluginAuthApi } from "@src/api/auth";
import { createPluginApi } from "@src/api/plugin";
import { createStorageApi } from "@src/api/storage";
import { createTimerApi } from "@src/api/timer";
import type { TimerApi } from "@src/api/timer";
import { publicTimerApi } from "@src/api/timer";
import { createWorkspaceApi } from "@src/api/workspace";
import { createInternalRuntime } from "@src/internal";
import type { InternalRuntime } from "@src/internal";
import { createNavbarController } from "@src/navbar";
import { createNavbarThemeReceiver } from "@src/navbar";
import type { PluginTransport } from "@src/transport/types";

/// 页面运行环境：不同承载页面提供各自的 DOM/位置/本地读取实现。
export interface CogxRuntimeEnvironment {
  isTop: boolean;
  getVisible: () => boolean;
  reloadPage?: () => void;
  baseHref?: string;
  localFetch?: LocalFetchHandler;
  /// Weblet 同步注入的 navbar 主题样式；一般插件为空，走异步推送。
  navbarThemeCss?: string;
}

/// 装配结果：window.cogx 对象与该窗口共用的内部运行时句柄。
export interface CogxWindowServices {
  cogx: {
    instance: ReturnType<typeof toCogxInstance>;
    meta: ReturnType<typeof toCogxMeta>;
    /// 当前用户配置值；属性直读，随控制中心保存后的内部推送整体替换。
    readonly config: Record<string, JsonValue>;
    storage: ReturnType<typeof createStorageApi>;
    workspace: ReturnType<typeof createWorkspaceApi>;
    fetch: ReturnType<typeof createFetch>;
    timer: ReturnType<typeof publicTimerApi>;
    plugin: ReturnType<typeof createPluginApi>;
    notify: ReturnType<typeof createNotifyApi>["notify"];
    confirm: ReturnType<typeof createNotifyApi>["confirm"];
    openUrl: ReturnType<typeof createOpenUrlApi>["openUrl"];
    requestAuth: ReturnType<typeof createPluginAuthApi>["requestAuth"];
    on: EventsApi["on"];
    off: EventsApi["off"];
    emit: EventsApi["emit"];
  };
  events: EventsApi;
  timers: TimerApi;
  internal: InternalRuntime;
}

// 创建插件窗口服务：注册推送分发链并组装只读 window.cogx 对象。
export function createCogxWindow(
  transport: PluginTransport,
  bootstrap: PluginBootstrap,
  runtime: CogxRuntimeEnvironment,
): CogxWindowServices {
  const navbar = createNavbarController({
    bootstrap,
    isTop: runtime.isTop,
    initialThemeCss: runtime.navbarThemeCss ?? "",
  });
  const navbarTheme = createNavbarThemeReceiver((css) => {
    navbar.setThemeCss(css);
  });
  const internal = createInternalRuntime({
    transport,
    isTop: runtime.isTop,
    getVisible: runtime.getVisible,
    reloadPage: runtime.reloadPage,
    onInject: (frame, payload) => {
      navbarTheme(frame, payload);
    },
    onNavbarState: (enabled) => {
      navbar.setEnabled(enabled);
    },
    onThemeLinks: (links) => {
      replaceThemeLinks(links);
    },
  });
  const events = createEventsApi(transport);
  const timers = createTimerApi(transport);
  const language = createLanguageState(bootstrap.language ?? null);
  const auth = createAuthState(bootstrap.auth);
  const config = createConfigState(bootstrap.config as JsonValue | undefined);
  const pluginApi = createPluginApi(transport);
  transport.setPushHandler((frame, payload) => {
    // 实例上下文变化先同步到 cogx.instance，再继续交给插件订阅回调。
    if (frame.event === "instance-change") {
      const changes = parseInstanceChanges(frame.data);
      if (changes.includes("language")) {
        language.applyPush(frame.data);
      }
      if (changes.includes("auth") && typeof frame.data === "object" && frame.data !== null) {
        auth.applyPush((frame.data as Record<string, unknown>)["auth"]);
      }
    }
    // 内部配置快照只用于刷新 cogx.config，不暴露给插件订阅；随后宿主会推公开 config 事件。
    if (frame.event === "_cogx_config") {
      config.applyPush(frame.data);
      return;
    }
    // 定时回调与内部保留事件先消费，再交给插件业务订阅。
    if (timers.dispatchPush(frame)) {
      return;
    }
    if (internal.handlePush(frame, payload)) {
      return;
    }
    events.dispatchPush(frame, payload);
  });
  const storage = createStorageApi(transport);
  const workspace = createWorkspaceApi(transport);
  const cogxFetch = createFetch(transport, {
    baseHref: runtime.baseHref,
    localFetch: runtime.localFetch,
  });
  const notifyApi = createNotifyApi(transport);
  const openUrlApi = createOpenUrlApi(transport);
  const authApi = createPluginAuthApi(transport);
  const instance = toCogxInstance(
    bootstrap,
    () => language.get(),
    () => auth.get(),
  );
  const meta = Object.freeze(toCogxMeta(bootstrap));
  const cogx = Object.freeze({
    instance,
    meta,
    get config(): Record<string, JsonValue> {
      return config.get();
    },
    storage,
    workspace,
    fetch: cogxFetch,
    timer: Object.freeze(publicTimerApi(timers)),
    plugin: pluginApi,
    notify: notifyApi.notify,
    confirm: notifyApi.confirm,
    openUrl: openUrlApi.openUrl,
    requestAuth: authApi.requestAuth,
    on: events.on,
    off: events.off,
    emit: events.emit,
  });
  return { cogx, events, timers, internal };
}

// 替换一般插件文档里的主题样式链接，保持声明顺序。
function replaceThemeLinks(links: string[]): void {
  if (typeof document === "undefined" || document.head === null) {
    return;
  }
  const existing = document.head.querySelectorAll('link[name="cogx-theme"]');
  for (const node of existing) {
    node.remove();
  }
  for (const href of links) {
    const link = document.createElement("link");
    link.setAttribute("rel", "stylesheet");
    link.setAttribute("name", "cogx-theme");
    link.setAttribute("href", href);
    document.head.appendChild(link);
  }
}
