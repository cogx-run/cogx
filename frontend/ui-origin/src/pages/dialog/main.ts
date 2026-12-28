// 轻量对话框入口：按查询参数 type 挂载确认、通知、故障与授权提示 Vue 组件。

import "../../style/globals.css";
import "../../style/components.css";
import { createApp } from "vue";
import type { Component } from "vue";
import { createHostClient, errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { installContextMenuGuard, requireRoot } from "@src/ui/dom";
import { createHostEventCenter } from "@src/data/events";
import { applyThemeLinksEvent } from "@src/theme-links";
import { setupDeveloperToolbar } from "@src/ui/developer-toolbar";
import AuthPromptWindow from "@src/pages/dialog/AuthPromptWindow.vue";
import ConfirmDialogWindow from "@src/pages/dialog/ConfirmDialogWindow.vue";
import FaultDialogWindow from "@src/pages/dialog/FaultDialogWindow.vue";
import NotifyCard from "@src/pages/dialog/NotifyCard.vue";
import QuotaWarningWindow from "@src/pages/dialog/QuotaWarningWindow.vue";

const DIALOG_COMPONENTS: Record<string, Component> = {
  notify: NotifyCard,
  confirm: ConfirmDialogWindow,
  fault: FaultDialogWindow,
  auth: AuthPromptWindow,
  quota: QuotaWarningWindow,
};

// 读取 type 参数并挂载对应对话框界面。
async function boot(): Promise<void> {
  installContextMenuGuard();
  const root = requireRoot();
  root.className = "h-screen w-screen overflow-hidden";
  const params = new URLSearchParams(window.location.search);
  const dialogType = params.get("type") ?? "confirm";
  const component = DIALOG_COMPONENTS[dialogType];
  if (component === undefined) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-background p-6 text-sm text-muted-foreground";
    root.textContent = t("dialog.unsupported", { type: dialogType });
    return;
  }
  const client: HostClient | null = createHostClient();
  if (client === null) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-background p-6 text-sm text-muted-foreground";
    root.textContent = t("dialog.bootMissingBootstrap");
    return;
  }
  await initializeHostLanguage(client);
  const events = createHostEventCenter(client);
  events.subscribe("theme-links", (_event, data) => {
    applyThemeLinksEvent(data);
  });
  void setupDeveloperToolbar(client);
  createApp(component, { client }).mount(root);
}

void boot().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-background p-6 text-sm text-destructive";
    root.textContent = t("dialog.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] dialog boot failed", error);
});
