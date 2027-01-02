// 宿主页开发者工具栏装配：读取开发者模式设置，并随宿主推送即时显示或隐藏。
// 所有宿主独立窗口（含独立插件坞与独立弹窗窗口）统一调用；页内内嵌弹窗不单独挂载。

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
      void client.api.window.open_devtools({}).catch((error: unknown) => {
        console.warn("[cogx] open devtools failed", error);
      });
    },
  });
  client.onPush("developer_mode.changed", (data) => {
    toolbar.setEnabled(data.enabled);
  });
  try {
    const result = await client.api.settings.get();
    toolbar.setEnabled(result.developer_mode);
  } catch (error) {
    console.warn("[cogx] load developer mode failed", error);
  }
}
