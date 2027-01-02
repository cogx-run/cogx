// CogX 独立 Dock 窗口入口：校验参数并挂载 Vue 插件坞浮窗组件。

import "../../style/globals.css";
import "../../style/shell.css";
import "../../style/sidebar.css";
import "../../style/components.css";
import { createApp } from "vue";
import { createHostClient, errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { installContextMenuGuard, requireRoot } from "@src/ui/dom";
import { setupDeveloperToolbar } from "@src/ui/developer-toolbar";
import DockWindowApp from "@src/pages/dock/DockWindowApp.vue";

async function boot(): Promise<void> {
  installContextMenuGuard();
  const root = requireRoot();
  const params = new URLSearchParams(window.location.search);
  const workspaceId = params.get("workspace") ?? "";
  if (workspaceId.length === 0) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-card p-4 text-sm text-muted-foreground";
    root.textContent = t("dockPage.missingWorkspace");
    return;
  }
  const client: HostClient | null = createHostClient();
  if (client === null) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-card p-4 text-sm text-muted-foreground";
    root.textContent = t("dockPage.bootMissingBootstrap");
    return;
  }
  await initializeHostLanguage(client);
  void setupDeveloperToolbar(client);
  createApp(DockWindowApp, { client, workspaceId }).mount(root);
}

void boot().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-card p-4 text-sm text-destructive";
    root.textContent = t("dockPage.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] dock boot failed", error);
});
