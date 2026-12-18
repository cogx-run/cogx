// 注入脚本入口：一般插件（→ cogx-http.min.js）。
// 页面经 HTTP 静态资源与 WS 与宿主通信，令牌保存在闭包里。

import type { PushFrame } from "@shared/types/PushFrame";
import { createEventsApi } from "@src/api/events";
import type { EventsApi } from "@src/api/events";
import { createFetch } from "@src/api/fetch";
import { createNotifyApi } from "@src/api/notify";
import { createStorageApi } from "@src/api/storage";
import { createTimerApi, publicTimerApi } from "@src/api/timer";
import { createWorkspaceApi } from "@src/api/workspace";
import { parsePluginBootstrap } from "@src/bootstrap";
import { installDevtoolsButton } from "@src/devtools-button";
import { installDragRegion } from "@src/drag-region";
import { toCogxInstance, toCogxMeta } from "@src/bootstrap";
import { createInternalRuntime } from "@src/internal";
import { installContextMenuGuard, installPageLifecycle, waitForPageReady } from "@src/lifecycle";
import { createWsTransport } from "@src/transport/ws";

// 读取服务端注入的引导数据文本；标签缺失时返回 null。
function readBootstrapText(): string | null {
  const element = document.getElementById("cogx-bootstrap");
  if (element === null || !(element instanceof HTMLScriptElement)) {
    return null;
  }
  return element.textContent ?? "";
}

// 初始化 window.cogx，连接 WS，完成内部 ready 握手并挂载插件侧监听器。
function boot(): void {
  installContextMenuGuard();
  const rawBootstrap = readBootstrapText();
  if (rawBootstrap === null) {
    console.error("[cogx] bootstrap data missing; window.cogx disabled");
    return;
  }
  const bootstrap = parsePluginBootstrap(rawBootstrap);
  if (bootstrap === null) {
    console.error("[cogx] bootstrap data invalid; window.cogx disabled");
    return;
  }
  let eventsApi: EventsApi | null = null;
  const transport = createWsTransport({
    token: bootstrap.token,
    ws_url: bootstrap.ws_url,
  });
  installDragRegion(transport);
  const isTop = window.top === window;
  installDevtoolsButton(transport, isTop);
  let visible = document.visibilityState === "visible";
  const internalRuntime = createInternalRuntime({
    transport,
    isTop,
    getVisible: () => visible,
    reloadPage: () => {
      window.location.reload();
    },
  });
  const events = createEventsApi(transport);
  eventsApi = events;
  const timers = createTimerApi(transport);
  transport.setPushHandler((frame: PushFrame) => {
    // 定时回调走保留事件名，必须先于内部事件过滤处理。
    if (timers.dispatchPush(frame)) {
      return;
    }
    if (internalRuntime.handlePush(frame)) {
      return;
    }
    if (eventsApi !== null) {
      eventsApi.dispatchPush(frame);
    }
  });
  const storage = createStorageApi(transport);
  const workspace = createWorkspaceApi(transport);
  const cogxFetch = createFetch(transport);
  const notifyApi = createNotifyApi(transport);

  const instance = Object.freeze(toCogxInstance(bootstrap));
  const meta = Object.freeze(toCogxMeta(bootstrap));
  const cogx = Object.freeze({
    instance,
    meta,
    storage,
    workspace,
    fetch: cogxFetch,
    timer: Object.freeze(publicTimerApi(timers)),
    notify: notifyApi.notify,
    confirm: notifyApi.confirm,
    on: events.on,
    off: events.off,
    emit: events.emit,
  });
  Object.defineProperty(window, "cogx", {
    value: cogx,
    writable: false,
    configurable: false,
    enumerable: true,
  });

  let pageReady = false;
  let pageReadyReported = false;
  function flushPageReady(): void {
    if (!pageReady || pageReadyReported) {
      return;
    }
    pageReadyReported = true;
    transport.request("internal.page_ready", {}).catch(() => {
      // 页面加载阶段只记录，失败不阻断插件。
    });
  }

  // WS 打开后：先完成内部 ready 握手，再重放本地订阅，页面准备好后再补报 page_ready。
  transport.addOnOpen(() => {
    transport.request("internal.ready", internalRuntime.readyParams()).catch((error: unknown) => {
      console.error("[cogx] ready handshake failed", error);
    });
    internalRuntime.reportPageState();
  });
  transport.addOnOpen(() => {
    events.replaySubscriptions();
    timers.replayTimers();
  });
  transport.addOnOpen(() => {
    flushPageReady();
  });
  installPageLifecycle({
    onVisibilityChange: (nextVisible: boolean) => {
      visible = nextVisible;
      internalRuntime.reportPageState();
    },
    onPageHide: () => {
      internalRuntime.reportPageState();
      transport.dispose();
    },
  });
  waitForPageReady().then(() => {
    pageReady = true;
    flushPageReady();
  });
  transport.start();
}

boot();
