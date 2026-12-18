// CogX 控制中心入口：原生 TS + Tailwind，经宿主 API 管理窗口工作区与插件列表。

import "../style/globals.css";
import { createHostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { mountControlPage } from "@src/control/page";
import { installContextMenuGuard, requireRoot } from "@src/ui/dom";

// 初始化宿主客户端并挂载控制中心界面。
function boot(): void {
  installContextMenuGuard();
  const root = requireRoot();
  const client = createHostClient();
  if (client === null) {
    root.textContent = "CogX 控制中心初始化失败：缺少宿主引导数据。";
    return;
  }
  mountControlPage(client, root);
}

try {
  boot();
} catch (error) {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = `CogX 控制中心启动失败：${errorMessage(error)}`;
  }
  console.error("[cogx] control boot failed", error);
}
