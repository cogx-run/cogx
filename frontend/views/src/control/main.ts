// CogX 控制中心入口：Vue 3.5 管理台，统一通过 @host-api 与 Rust 宿主通信。

import "../style/globals.css";
import { watch } from "vue";
import { createApp } from "vue";
import { createI18n } from "vue-i18n";
import { createHostClient } from "@host-api/client";
import { errorMessage } from "@host-api/error";
import { initializeControlLanguage } from "@src/i18n/host-language";
import ControlApp from "@src/control/ControlApp.vue";
import {
  applyLanguage,
  currentLanguage,
  detectNavigatorLanguage,
  i18nMessages,
  t,
} from "@src/i18n";
import { installContextMenuGuard, requireRoot } from "@src/ui/dom";
import { installDevtoolsButton } from "@src/ui/devtools";

// 初始化宿主客户端、语言与 vue-i18n 后挂载 Vue 控制中心。
async function boot(): Promise<void> {
  installContextMenuGuard();
  const root = requireRoot();
  applyLanguage(detectNavigatorLanguage());
  const client = createHostClient();
  if (client === null) {
    root.textContent = t("shell.bootMissingBootstrap");
    return;
  }
  installDevtoolsButton(client.api, "control");
  await initializeControlLanguage(client);
  const i18n = createI18n({
    legacy: false,
    locale: currentLanguage.value,
    fallbackLocale: "en",
    messages: i18nMessages,
  });
  watch(currentLanguage, (language) => {
    i18n.global.locale.value = language;
  });
  createApp(ControlApp, { client }).use(i18n).mount(root);
}

boot().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = t("shell.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] control boot failed", error);
});
