// 注入脚本入口：一般插件（→ cogx-http.min.js）。
// 页面经 HTTP 静态资源与 WS 与宿主通信，令牌保存在闭包里。

import { createCogxWindow } from "@src/app";
import { parsePluginBootstrap } from "@src/bootstrap";
import { installDevtoolsButton } from "@src/devtools-button";
import { installDragRegion } from "@src/drag-region";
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
  const transport = createWsTransport({
    token: bootstrap.token,
    ws_url: bootstrap.ws_url,
  });
  installDragRegion(transport);
  const isTop = window.top === window;
  installDevtoolsButton(transport, isTop);
  let visible = document.visibilityState === "visible";
  const services = createCogxWindow(transport, bootstrap, {
    isTop,
    getVisible: () => visible,
    getFocused: () => document.hasFocus(),
    getReadyState: () => document.readyState,
    reloadPage: () => {
      window.location.reload();
    },
  });
  Object.defineProperty(window, "cogx", {
    value: services.cogx,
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

  // WS 打开后：先完成内部 ready 握手，再重放本地订阅与定时器。
  transport.addOnOpen(() => {
    transport.request("internal.ready", services.internal.readyParams()).catch((error: unknown) => {
      console.error("[cogx] ready handshake failed", error);
    });
    services.internal.reportPageState();
  });
  transport.addOnOpen(() => {
    services.events.replaySubscriptions();
    services.timers.replayTimers();
  });
  transport.addOnOpen(() => {
    flushPageReady();
  });
  installPageLifecycle({
    onVisibilityChange: (nextVisible: boolean) => {
      visible = nextVisible;
      services.internal.reportPageState();
    },
    onPageHide: () => {
      services.internal.reportPageState();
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
