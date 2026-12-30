// CogX 独立文件预览窗口入口：校验参数并挂载只读文件预览组件。

import "../../style/globals.css";
import "../../style/shell.css";
import "../../style/sidebar.css";
import "../../style/components.css";
import { createApp } from "vue";
import { createHostClient, errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { installVueI18n } from "@src/i18n/vue-i18n";
import { t } from "@src/i18n";
import { setupDeveloperToolbar } from "@src/ui/developer-toolbar";
import { installContextMenuGuard, requireRoot } from "@src/ui/dom";
import FilePreviewWindowApp from "@src/pages/file/FilePreviewWindowApp.vue";

async function boot(): Promise<void> {
  installContextMenuGuard();
  const root = requireRoot();
  const params = new URLSearchParams(window.location.search);
  const workspaceId = params.get("workspace") ?? "";
  const path = params.get("path") ?? "";
  if (workspaceId.length === 0 || path.length === 0) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-muted p-4 text-sm text-muted-foreground";
    root.textContent = t("filePage.missingParams");
    return;
  }
  const client: HostClient | null = createHostClient();
  if (client === null) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-muted p-4 text-sm text-muted-foreground";
    root.textContent = t("filePage.bootMissingBootstrap");
    return;
  }
  await initializeHostLanguage(client);
  void setupDeveloperToolbar(client);
  const app = createApp(FilePreviewWindowApp, { client, workspaceId, path });
  installVueI18n(app);
  app.mount(root);
}

void boot().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-muted p-4 text-sm text-destructive";
    root.textContent = t("filePage.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] file preview boot failed", error);
});
