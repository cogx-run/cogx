// 注入脚本入口：Weblet（→ plugin-api-ipc.min.js）。
// 由引擎级初始化脚本注入远程页面，调用与推送走 Tauri IPC，身份由宿主按 WebView 标签绑定。

import { parsePluginBootstrap } from "@src/bootstrap";
import { installNewWindowGuard, urlMatchesOpenExternal } from "@src/new-window";
import { startCogxPage } from "@src/page";
import { createIpcTransport } from "@src/transport/ipc";
import { WEBLET_BASE_HREF, createWebletLocalFetch, readWebletBootstrapText } from "@src/weblet";

// 初始化 Weblet 的 window.cogx：走 IPC 传输、虚拟插件根与 IPC 文件代读。
// Weblet 保留 WebView 原生右键菜单，不安装右键屏蔽。
function boot(): void {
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
  const transport = createIpcTransport({});
  const baseOrigin = new URL(WEBLET_BASE_HREF).origin;
  const rawNavbarCss = (window as unknown as Record<string, unknown>)["__COGX_NAVBAR_THEME_CSS__"];
  const services = startCogxPage(transport, bootstrap, {
    isTop: true,
    baseHref: WEBLET_BASE_HREF,
    localFetch: createWebletLocalFetch(transport, baseOrigin),
    navbarThemeCss: typeof rawNavbarCss === "string" ? rawNavbarCss : "",
  });
  // 引导数据保持 snake_case；公开 meta 的 openExternal 映射在 toCogxMeta 中完成。
  const openExternal = bootstrap.meta.weblet?.open_external ?? [];
  installNewWindowGuard({
    openUrl: (url) => services.cogx.openUrl({ url }),
    openExternal: (url) => urlMatchesOpenExternal(url, openExternal),
    navigate: (url) => {
      window.location.href = url;
    },
  });
}

boot();
