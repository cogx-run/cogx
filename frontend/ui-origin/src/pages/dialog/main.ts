// 轻量对话框入口：按查询参数 type 区分确认、通知、故障与授权提示弹窗。

import "../../style/globals.css";
import { errorMessage } from "@cogx/ui-api/error";
import { t } from "@src/i18n";
import { mountAuthDialog } from "@src/pages/dialog/auth";
import { mountConfirmDialog } from "@src/pages/dialog/confirm";
import { mountFaultDialog } from "@src/pages/dialog/fault";
import { mountNotifyCard } from "@src/pages/dialog/notify";
import { installContextMenuGuard, requireRoot } from "@src/ui/dom";

// 读取 type 参数并挂载对应对话框界面。
async function boot(): Promise<void> {
  installContextMenuGuard();
  const root = requireRoot();
  const params = new URLSearchParams(window.location.search);
  const dialogType = params.get("type") ?? "confirm";
  if (dialogType === "notify") {
    await mountNotifyCard(root);
    return;
  }
  if (dialogType === "confirm") {
    await mountConfirmDialog(root);
    return;
  }
  if (dialogType === "fault") {
    await mountFaultDialog(root);
    return;
  }
  if (dialogType === "auth") {
    await mountAuthDialog(root);
    return;
  }
  root.textContent = t("dialog.unsupported", { type: dialogType });
}

void boot().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = t("dialog.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] dialog boot failed", error);
});
