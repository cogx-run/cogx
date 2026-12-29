// CogX 独立分屏预设窗口入口：校验参数并挂载 Vue 预设视口组件。

import "../../style/globals.css";
import "../../style/shell.css";
import "../../style/sidebar.css";
import "../../style/components.css";
import { createApp } from "vue";
import { createHostClient, errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { setupDeveloperToolbar } from "@src/ui/developer-toolbar";
import { installContextMenuGuard, requireRoot } from "@src/ui/dom";
import PresetsWindowApp from "@src/pages/presets/PresetsWindowApp.vue";

async function boot(): Promise<void> {
  installContextMenuGuard();
  const root = requireRoot();
  const params = new URLSearchParams(window.location.search);
  const workspaceId = params.get("workspace") ?? "";
  const presetId = params.get("preset") ?? "";
  const wallpaper = params.get("wallpaper") === "1";
  if (workspaceId.length === 0 || presetId.length === 0) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-muted p-4 text-sm text-muted-foreground";
    root.textContent = t("presetsPage.missingParams");
    return;
  }
  const client: HostClient | null = createHostClient();
  if (client === null) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-muted p-4 text-sm text-muted-foreground";
    root.textContent = t("presetsPage.bootMissingBootstrap");
    return;
  }
  await initializeHostLanguage(client);
  if (!wallpaper) {
    void setupDeveloperToolbar(client);
  }
  createApp(PresetsWindowApp, { client, workspaceId, presetId, wallpaper }).mount(root);
}

void boot().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-muted p-4 text-sm text-destructive";
    root.textContent = t("presetsPage.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] presets boot failed", error);
});
