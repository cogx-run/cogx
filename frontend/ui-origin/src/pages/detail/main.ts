// CogX 独立详情窗口入口：校验参数并挂载插件详情、分屏预设编辑或说明书组件。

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
import DetailWindowApp from "@src/pages/detail/DetailWindowApp.vue";

async function boot(): Promise<void> {
  installContextMenuGuard();
  const root = requireRoot();
  const params = new URLSearchParams(window.location.search);
  const workspaceId = params.get("workspace") ?? "";
  const kind = params.get("kind") ?? "";
  const targetId = params.get("target") ?? "";
  if (workspaceId.length === 0 || kind.length === 0) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-muted p-4 text-sm text-muted-foreground";
    root.textContent = t("detailPage.missingParams");
    return;
  }
  const client: HostClient | null = createHostClient();
  if (client === null) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-muted p-4 text-sm text-muted-foreground";
    root.textContent = t("detailPage.bootMissingBootstrap");
    return;
  }
  await initializeHostLanguage(client);
  void setupDeveloperToolbar(client);
  const app = createApp(DetailWindowApp, { client, workspaceId, kind, targetId });
  installVueI18n(app);
  app.mount(root);
}

void boot().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.className =
      "flex h-screen w-screen items-center justify-center bg-muted p-4 text-sm text-destructive";
    root.textContent = t("detailPage.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] detail window boot failed", error);
});
