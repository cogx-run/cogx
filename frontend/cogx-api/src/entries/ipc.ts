// 注入脚本入口：Weblet（→ cogx-ipc.min.js）。
// 由引擎级初始化脚本注入远程页面，调用与推送走 Tauri IPC，令牌保存在闭包里。

import { parsePluginBootstrap } from "@src/bootstrap";
import { installDevtoolsButton } from "@src/devtools-button";
import { installContextMenuGuard } from "@src/lifecycle";
import { installNewWindowGuard, urlMatchesStayInWindow } from "@src/new-window";
import { startCogxPage } from "@src/page";
import { createIpcTransport } from "@src/transport/ipc";
import {
  WEBLET_BASE_HREF,
  createWebletLocalFetch,
  injectWebletBody,
  readWebletBootstrapText,
} from "@src/weblet";

// 初始化 Weblet 的 window.cogx：走 IPC 传输、虚拟插件根与 IPC 文件代读。
function boot(): void {
  installContextMenuGuard();
  const rawBootstrap = readWebletBootstrapText();
  if (rawBootstrap === null) {
    console.error("[cogx] ipc bootstrap data missing; window.cogx disabled");
    return;
  }
  const bootstrap = parsePluginBootstrap(rawBootstrap);
  if (bootstrap === null) {
    console.error("[cogx] ipc bootstrap data invalid; window.cogx disabled");
    return;
  }
  if (bootstrap.transport !== "ipc") {
    console.error("[cogx] bootstrap transport is not ipc; window.cogx disabled");
    return;
  }
  const transport = createIpcTransport({ token: bootstrap.token });
  installDevtoolsButton(transport, true);
  const baseOrigin = new URL(WEBLET_BASE_HREF).origin;
  const services = startCogxPage(transport, bootstrap, {
    isTop: true,
    baseHref: WEBLET_BASE_HREF,
    localFetch: createWebletLocalFetch(transport, baseOrigin),
  });
  const stayInWindow = bootstrap.meta.weblet?.stay_in_window ?? [];
  installNewWindowGuard({
    openUrl: (url) => services.cogx.openUrl({ url }),
    stayInWindow: (url) => urlMatchesStayInWindow(url, stayInWindow),
    navigate: (url) => {
      window.location.href = url;
    },
  });
  injectWebletBody(bootstrap.weblet_body ?? "");
}

boot();
