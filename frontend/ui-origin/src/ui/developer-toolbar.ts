// 宿主页开发者工具栏装配：读取开发者模式设置，并随宿主推送即时显示或隐藏。
// 仅控制中心、工作区主窗与场景预设窗调用；独立程序坞与弹窗窗口不挂载。

import type { HostClient } from "@cogx/ui-api";
import { createDeveloperToolbar } from "@cogx/shared/developer-toolbar";
import { createHostEventCenter } from "@src/data/events";
import { t } from "@src/i18n";

// 挂载宿主页开发者工具栏：仅开发者模式开启时显示，默认收起。
export async function setupDeveloperToolbar(client: HostClient): Promise<void> {
  const toolbar = createDeveloperToolbar({
    labels: {
      refresh: t("developerToolbar.refresh"),
      devtools: t("developerToolbar.devtools"),
      toggle: t("developerToolbar.toggle"),
    },
    onOpenDevtools: () => {
      void client.api.ui.devtools.open({}).catch((error: unknown) => {
        console.warn("[cogx] open devtools failed", error);
      });
    },
  });
  createHostEventCenter(client).subscribe("developer-mode-changed", (_event, data) => {
    if (typeof data === "object" && data !== null) {
      const enabled = (data as Record<string, unknown>)["enabled"];
      if (typeof enabled === "boolean") {
        toolbar.setEnabled(enabled);
      }
    }
  });
  try {
    const result = await client.api.settings.get();
    toolbar.setEnabled(result.settings.developer_mode);
  } catch (error) {
    console.warn("[cogx] load developer mode failed", error);
  }
}
