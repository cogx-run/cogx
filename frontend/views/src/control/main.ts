// CogX 控制中心入口：Vue 3.5 管理台，统一通过 @src/api 与 Rust 宿主通信。

import "../style/globals.css";
import { createApp } from "vue";
import { createHostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import ControlApp from "@src/control/ControlApp.vue";
import { installContextMenuGuard, requireRoot } from "@src/ui/dom";
import { installDevtoolsButton } from "@src/ui/devtools";

// 初始化宿主客户端并挂载 Vue 控制中心。
function boot(): void {
  installContextMenuGuard();
  const root = requireRoot();
  const client = createHostClient();
  if (client === null) {
    root.textContent = "CogX 控制中心初始化失败：缺少宿主引导数据。";
    return;
  }
  installDevtoolsButton(client.api, "control");
  createApp(ControlApp, { client }).mount(root);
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
