// CogX 控制中心入口：Vue 3.5 管理台，统一通过 @cogx/ui-api 与 Rust 宿主通信。

import "../style/globals.css";
import "../style/shell.css";
import "../style/sidebar.css";
import "../style/components.css";
import { createApp } from "vue";
import { createHostClient, errorMessage } from "@cogx/ui-api";
import { initializeControlLanguage } from "@src/i18n/host-language";
import { installVueI18n } from "@src/i18n/vue-i18n";
import ControlApp from "@src/control/ControlApp.vue";
import { createControlStore } from "@src/control/store";
import { t } from "@src/i18n";
import { setupDeveloperToolbar } from "@src/ui/developer-toolbar";
import { installContextMenuGuard, requireRoot } from "@src/ui/dom";

// 初始化宿主客户端、语言与 vue-i18n 后挂载 Vue 控制中心。
async function boot(): Promise<void> {
  installContextMenuGuard();
  const root = requireRoot();
  const client = createHostClient();
  if (client === null) {
    root.textContent = t("shell.bootMissingBootstrap");
    return;
  }
  // 先创建数据仓库并订阅推送，避免宿主在连接建立瞬间补发的 settings-open 等事件丢失。
  const store = createControlStore(client);
  await initializeControlLanguage(client);
  void setupDeveloperToolbar(client);
  const app = createApp(ControlApp, { client, store });
  installVueI18n(app);
  app.mount(root);
}

boot().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = t("shell.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] control boot failed", error);
});
