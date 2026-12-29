// 工作区主窗入口：校验工作区参数后挂载 Vue 外壳组件。
// 蓝图位置：frontend/ui-origin/workspace.html → /src/pages/workspace/main.ts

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
import WorkspaceApp from "@src/pages/workspace/WorkspaceApp.vue";

// 入口：校验工作区参数并挂载主窗。
async function boot(): Promise<void> {
  installContextMenuGuard();
  const root = requireRoot();
  root.className = "h-full w-full overflow-hidden";
  const params = new URLSearchParams(window.location.search);
  const workspaceId = params.get("workspace") ?? "";
  if (workspaceId.length === 0) {
    root.className =
      "flex h-full w-full items-center justify-center bg-background p-6 text-sm text-muted-foreground";
    root.textContent = t("workspacePage.missingWorkspace");
    return;
  }
  const client: HostClient | null = createHostClient();
  if (client === null) {
    root.className =
      "flex h-full w-full items-center justify-center bg-background p-6 text-sm text-muted-foreground";
    root.textContent = t("workspacePage.bootMissingBootstrap");
    return;
  }
  await initializeHostLanguage(client);
  void setupDeveloperToolbar(client);
  const app = createApp(WorkspaceApp, { client, workspaceId });
  installVueI18n(app);
  app.mount(root);
}

void boot().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.className =
      "flex h-full w-full items-center justify-center bg-background p-6 text-sm text-destructive";
    root.textContent = t("workspacePage.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] workspace boot failed", error);
});
