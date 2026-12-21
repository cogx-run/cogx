// 授权提示窗：展示宿主发起的插件授权申请，按钮经消息总线定位控制中心插件授权页。

import { createHostClient } from "@host-api/client";
import { errorMessage } from "@host-api/error";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { createElement } from "@src/ui/dom";
import { installDevtoolsButton } from "@src/ui/devtools";

// 挂载授权提示窗并绑定取消/去授权操作。
export function mountAuthDialog(root: HTMLElement): void {
  const params = new URLSearchParams(window.location.search);
  const workspaceId = params.get("workspace_id") ?? "";
  const pluginId = params.get("plugin_id") ?? "";
  if (workspaceId.length === 0 || pluginId.length === 0) {
    root.textContent = t("authPrompt.missingParams");
    return;
  }
  const client = createHostClient();
  if (client === null) {
    root.textContent = t("authPrompt.bootMissingBootstrap");
    return;
  }
  const hostClient = client;
  initializeHostLanguage(hostClient, false);
  installDevtoolsButton(hostClient.api, params.get("window_label") ?? "dialog");

  root.className =
    "flex h-screen w-screen flex-col justify-between gap-3 bg-white p-4 text-slate-900";
  const content = createElement("div", "flex min-h-0 flex-1 flex-col gap-2");
  const title = createElement("h1", "text-sm font-semibold text-slate-900", "");
  const message = createElement("p", "whitespace-pre-wrap break-words text-xs text-slate-600", "");
  content.appendChild(title);
  content.appendChild(message);
  root.appendChild(content);

  const footer = createElement("div", "flex flex-col items-end gap-2");
  const buttons = createElement("div", "flex items-center gap-2");
  const cancelButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-3 py-1 text-xs text-slate-700 hover:border-slate-400",
    "",
  );
  const openButton = createElement(
    "button",
    "rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500",
    "",
  );
  cancelButton.type = "button";
  openButton.type = "button";
  buttons.appendChild(cancelButton);
  buttons.appendChild(openButton);
  footer.appendChild(buttons);
  root.appendChild(footer);

  const errorBox = createElement("p", "hidden text-[11px] text-rose-600");
  root.appendChild(errorBox);

  // 按当前语言刷新全部界面文案。
  function applyTexts(): void {
    title.textContent = t("authPrompt.title");
    message.textContent = t("authPrompt.message", { plugin: pluginId });
    cancelButton.textContent = t("authPrompt.cancel");
    openButton.textContent = t("authPrompt.open");
  }
  applyTexts();

  hostClient.api.onPush((event) => {
    if (event === "language-changed") {
      applyTexts();
    }
  });

  cancelButton.addEventListener("click", () => {
    cancelButton.disabled = true;
    openButton.disabled = true;
    void hostClient.api.dismissAuth().catch((error: unknown) => {
      errorBox.className = "text-[11px] text-rose-600";
      errorBox.textContent = errorMessage(error);
      cancelButton.disabled = false;
      openButton.disabled = false;
    });
  });
  openButton.addEventListener("click", () => {
    cancelButton.disabled = true;
    openButton.disabled = true;
    void hostClient.api.permissionOpenCenter(workspaceId, pluginId).catch((error: unknown) => {
      errorBox.className = "text-[11px] text-rose-600";
      errorBox.textContent = t("authPrompt.failed", { message: errorMessage(error) });
      cancelButton.disabled = false;
      openButton.disabled = false;
    });
  });
}
