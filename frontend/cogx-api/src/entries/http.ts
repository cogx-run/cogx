// 注入脚本入口：一般插件（→ cogx-http.min.js）。
// 页面经 HTTP 静态资源与 WS 与宿主通信，令牌保存在闭包里。

import { parsePluginBootstrap } from "@src/bootstrap";
import { installDevtoolsButton } from "@src/devtools-button";
import { installDragRegion } from "@src/drag-region";
import { installContextMenuGuard } from "@src/lifecycle";
import { installNewWindowGuard } from "@src/new-window";
import { startCogxPage } from "@src/page";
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
  if (bootstrap.transport !== "ws" || bootstrap.ws_url === null) {
    console.error("[cogx] bootstrap transport is not ws; window.cogx disabled");
    return;
  }
  const transport = createWsTransport({
    token: bootstrap.token,
    ws_url: bootstrap.ws_url,
  });
  installDragRegion(transport);
  const isTop = window.top === window;
  installDevtoolsButton(transport, isTop);
  const services = startCogxPage(transport, bootstrap, { isTop });
  installNewWindowGuard({
    openUrl: (url) => services.cogx.openUrl({ url }),
  });
}

boot();
