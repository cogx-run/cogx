// 注入脚本入口：一般插件（→ cogx-http.min.js）。
// 页面经 HTTP 静态资源与 WS 与宿主通信，令牌保存在闭包里。

import type { PushFrame } from "@shared/types/PushFrame";
import { createEventsApi } from "@src/api/events";
import type { EventsApi } from "@src/api/events";
import { parsePluginBootstrap } from "@src/bootstrap";
import { toCogxInstance } from "@src/bootstrap";
import { createWsTransport } from "@src/transport/ws";

// 读取服务端注入的引导数据文本；标签缺失时返回 null。
function readBootstrapText(): string | null {
  const element = document.getElementById("cogx-bootstrap");
  if (element === null || !(element instanceof HTMLScriptElement)) {
    return null;
  }
  return element.textContent ?? "";
}

// 初始化 window.cogx，连接 WS 并完成内部 ready 握手。
function boot(): void {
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
  transport.setPushHandler((frame: PushFrame) => {
    if (eventsApi !== null) {
      eventsApi.dispatchPush(frame);
    }
  });
  const events = createEventsApi(transport);
  eventsApi = events;

  const instance = Object.freeze(toCogxInstance(bootstrap));
  const cogx = Object.freeze({
    instance,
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

  // WS 打开后：先完成内部 ready 握手，再重放本地订阅。
  transport.addOnOpen(() => {
    transport.request("internal.ready", {}).catch((error: unknown) => {
      console.error("[cogx] ready handshake failed", error);
    });
  });
  transport.addOnOpen(() => {
    events.replaySubscriptions();
  });
  window.addEventListener("load", () => {
    transport.request("internal.page_ready", {}).catch(() => {
      // 页面加载阶段只记录，失败不阻断插件。
    });
  });
  transport.start();
}

boot();
