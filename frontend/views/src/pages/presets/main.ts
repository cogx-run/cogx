// CogX 分屏预设大窗入口（纯 TS 原生多 Webview 插槽容器）。

import "../../style/globals.css";
import { createHostClient } from "@src/api/client";
import { installDevtoolsButton } from "@src/ui/devtools";
import { createElement, installContextMenuGuard, requireRoot } from "@src/ui/dom";

// 挂载空白预设骨架并安装开发工具按钮。
function boot(): void {
  installContextMenuGuard();
  const root = requireRoot();
  root.className =
    "flex h-screen w-screen items-center justify-center bg-slate-50 text-xs text-slate-500";
  root.appendChild(createElement("span", "", "CogX 分屏预设"));
  const client = createHostClient();
  if (client !== null) {
    installDevtoolsButton(client.api, "presets");
  }
}

try {
  boot();
} catch (error) {
  console.error("[cogx] presets boot failed", error);
}
