// 宿主页开发者工具栏装配：读取开发者模式设置，并随宿主推送即时显示或隐藏。
// 控制中心、工作区主窗、分屏预设窗与独立弹窗窗口统一调用；独立插件坞不挂载。

import type { HostClient } from "@cogx/ui-api";
import { createDeveloperToolbar } from "@cogx/shared/developer-toolbar";
import { t } from "@src/i18n";

// 挂载宿主页开发者工具栏：仅开发者模式开启时显示，默认收起。
export async function setupDeveloperToolbar(client: HostClient): Promise<void> {
  const toolbar = createDeveloperToolbar({
    labels: {
      refresh: t("developerToolbar.refresh"),
      devtools: t("developerToolbar.devtools"),
    },
    onOpenDevtools: () => {
      void client.api.window.devtools.open({}).catch((error: unknown) => {
        console.warn("[cogx] open devtools failed", error);
      });
    },
  });
  client.onPush("developer-mode-changed", (data) => {
    toolbar.setEnabled(data.enabled);
  });
  try {
    const result = await client.api.settings.get();
    toolbar.setEnabled(result.settings.developer_mode);
  } catch (error) {
    console.warn("[cogx] load developer mode failed", error);
  }
}
