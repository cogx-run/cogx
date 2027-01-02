// 插件窗口装配：把传输实现、引导数据与页面运行环境组装成同一套 window.cogx。
// 一般插件走 WS、Weblet 走 Tauri IPC，两边共享这里的 API 装配，业务层不感知传输差异。

import type { PluginBootstrap } from "@cogx/shared/types/PluginBootstrap";
import { PLUGIN_EVENT_INSTANCE_CHANGE } from "@cogx/shared/types/events";
import {
  PLUGIN_METHOD_INTERNAL_OPEN_DEVTOOLS,
  PLUGIN_METHOD_INTERNAL_OPEN_PLUGIN_SETTINGS,
} from "@cogx/shared/types/methods";
import { createDeveloperToolbar } from "@cogx/shared/developer-toolbar";
import type { DeveloperToolbar } from "@cogx/shared/developer-toolbar";
import { createAuthState, parseInstanceChanges } from "@src/auth";
import { toCogxInstance, toCogxMeta } from "@src/bootstrap";
import { createConfigState } from "@src/config";
import { createLanguageState } from "@src/language";
import { createEventsApi } from "@src/api/events";
import { createShortcutsRuntime } from "@src/api/shortcuts";
import type { EventsRuntime } from "@src/api/events";
import { createFetch } from "@src/api/fetch";
import type { LocalFetchHandler } from "@src/api/fetch";
import { createNotifyApi } from "@src/api/notify";
import { createOpenUrlApi } from "@src/api/open-url";
import { createPluginAuthApi } from "@src/api/auth";
import { createPluginApi } from "@src/api/plugin";
import { createStorageApi } from "@src/api/storage";
import { createWindowApi } from "@src/api/window";
import { createTimerApi, publicTimerApi } from "@src/api/timer";
import type { TimerRuntime } from "@src/api/timer";
import { createWorkspaceApi } from "@src/api/workspace";
import { createInternalRuntime, INTERNAL_CONFIG_EVENT } from "@src/internal";
import type { InternalRuntime } from "@src/internal";
import { createNavbarController, createNavbarThemeReceiver } from "@src/navbar";
import { replaceThemeLinks } from "@cogx/shared/protocol/theme-links";
import type { Cogx, JsonValue } from "@src/public-types";
import type { PluginTransport } from "@src/transport/types";
import { createWebletBaseCssReceiver } from "@src/weblet";

/// 页面运行环境：不同承载页面提供各自的 DOM/位置/本地读取实现。
export interface CogxRuntimeEnvironment {
  isTop: boolean;
  getVisible: () => boolean;
  reloadPage?: () => void;
  baseHref?: string;
  localFetch?: LocalFetchHandler;
  /// Weblet 同步注入的导航栏主题样式；一般插件为空，走异步推送。
  navbarThemeCss?: string;
}

/// 装配结果：window.cogx 对象与该窗口共用的内部运行时句柄。
export interface CogxWindowServices {
  cogx: Cogx;
  events: EventsRuntime;
  timers: TimerRuntime;
  internal: InternalRuntime;
}

// 创建插件窗口服务：注册推送分发链并组装只读 window.cogx 对象。
export function createCogxWindow(
  transport: PluginTransport,
  bootstrap: PluginBootstrap,
  runtime: CogxRuntimeEnvironment,
): CogxWindowServices {
  // 导航栏挂载在所有顶层插件页（Solo、Weblet 与 Dock iframe），多页面内嵌的同源 iframe 不挂载。
  const navbar = createNavbarController({
    bootstrap,
    isTop: runtime.isTop,
    initialThemeCss: runtime.navbarThemeCss ?? "",
    onOpenSettings: () => {
      void transport
        .request(PLUGIN_METHOD_INTERNAL_OPEN_PLUGIN_SETTINGS, {})
        .catch((error: unknown) => {
          console.warn("[cogx] open plugin settings failed", error);
        });
    },
  });
  const navbarTheme = createNavbarThemeReceiver((css) => {
    navbar.setThemeCss(css);
  });
  const webletBaseCss = createWebletBaseCssReceiver();
  // 开发者工具栏只挂在一般插件 Solo 顶层页面；Weblet 由导航栏提供刷新，Dock iframe 不挂载。
  const developerToolbar = createPluginDeveloperToolbar(transport, bootstrap, runtime.isTop);
  const internal = createInternalRuntime({
    transport,
    isTop: runtime.isTop,
    getVisible: runtime.getVisible,
    reloadPage: runtime.reloadPage,
    onInject: (frame) => {
      navbarTheme(frame);
      webletBaseCss(frame);
    },
    onNavbarState: (enabled) => {
      navbar.setEnabled(enabled);
    },
    onThemeLinks: (links) => {
      replaceThemeLinks(links);
    },
    onDeveloperMode: (enabled) => {
      developerToolbar?.setEnabled(enabled);
    },
  });
  developerToolbar?.setEnabled(bootstrap.developer_mode);
  const events = createEventsApi(transport);
  const timers = createTimerApi(transport);
  const shortcuts = createShortcutsRuntime(bootstrap.meta.shortcuts ?? []);
  const language = createLanguageState(bootstrap.language);
  const auth = createAuthState(bootstrap.auth);
  const config = createConfigState(bootstrap.config);
  transport.setPushHandler((frame, payload) => {
    // 实例上下文变化先同步到 cogx.instance，再继续交给插件订阅回调。
    if (frame.event === PLUGIN_EVENT_INSTANCE_CHANGE) {
      const changes = parseInstanceChanges(frame.data);
      if (changes.includes("language")) {
        language.applyPush(frame.data);
      }
      if (changes.includes("auth") && typeof frame.data === "object" && frame.data !== null) {
        auth.applyPush((frame.data as Record<string, unknown>)["auth"]);
      }
    }
    // 内部配置快照只用于刷新 cogx.config，不暴露给插件订阅；随后宿主会推公开 config 事件。
    if (frame.event === INTERNAL_CONFIG_EVENT) {
      config.applyPush(frame.data);
      return;
    }
    // 定时回调与内部保留事件先消费，再交给插件业务订阅。
    if (timers.dispatchPush(frame)) {
      return;
    }
    if (shortcuts.handlePush(frame.event, frame.data)) {
      return;
    }
    if (internal.handlePush(frame, payload)) {
      return;
    }
    events.dispatchPush(frame, payload);
  });
  const storage = Object.freeze(createStorageApi(transport));
  const workspace = Object.freeze(createWorkspaceApi(transport));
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
  const cogx: Cogx = Object.freeze({
    instance,
    meta,
    get config(): Readonly<Record<string, JsonValue>> {
      return config.get();
    },
    storage,
    workspace,
    fetch: cogxFetch,
    timer: Object.freeze(publicTimerApi(timers)),
    plugin: Object.freeze(createPluginApi(transport)),
    window: Object.freeze(createWindowApi(transport)),
    notify: notifyApi.notify,
    confirm: notifyApi.confirm,
    openUrl: openUrlApi.openUrl,
    requestAuth: authApi.requestAuth,
    shortcuts: Object.freeze({ on: shortcuts.on }),
    on: events.on,
    off: events.off,
    emit: events.emit,
  });
  return { cogx, events, timers, internal };
}

// 创建一般插件 Solo 顶层页面的开发者工具栏；Weblet 与 Dock iframe 返回 null。
function createPluginDeveloperToolbar(
  transport: PluginTransport,
  bootstrap: PluginBootstrap,
  isTop: boolean,
): DeveloperToolbar | null {
  const eligible = isTop && bootstrap.transport === "ws" && bootstrap.instance.mode === "solo";
  if (!eligible) {
    return null;
  }
  const labels =
    bootstrap.language === "en"
      ? { refresh: "Refresh", devtools: "Open DevTools" }
      : { refresh: "刷新", devtools: "打开开发者工具" };
  return createDeveloperToolbar({
    labels,
    onOpenDevtools: () => {
      void transport.request(PLUGIN_METHOD_INTERNAL_OPEN_DEVTOOLS, {}).catch((error: unknown) => {
        console.warn("[cogx] open devtools failed", error);
      });
    },
  });
}
