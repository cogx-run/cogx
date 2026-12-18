// CogX 独立 Dock 导航窗入口（纯 TS，只加入口，不承载插件页面）。

import "../../style/globals.css";
import { createHostClient } from "@src/api/client";
import { installDevtoolsButton } from "@src/ui/devtools";
import { createElement, installContextMenuGuard, requireRoot } from "@src/ui/dom";

// 挂载空白 Dock 骨架并安装开发工具按钮。
function boot(): void {
  installContextMenuGuard();
  const root = requireRoot();
  root.className =
    "flex h-screen w-screen items-center justify-center bg-slate-50 text-xs text-slate-500";
  root.appendChild(createElement("span", "", "CogX Dock"));
  const client = createHostClient();
  if (client !== null) {
    installDevtoolsButton(client.api, "dock");
  }
}

try {
  boot();
} catch (error) {
  console.error("[cogx] dock boot failed", error);
}
