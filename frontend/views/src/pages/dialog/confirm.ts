// 确认浮窗：展示插件或宿主语义键决定的标题/正文/按钮文字，返回用户选择。

import { createHostClient } from "@host-api/client";
import { errorMessage } from "@host-api/error";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { createElement } from "@src/ui/dom";
import { installDevtoolsButton } from "@src/ui/devtools";

// 挂载确认浮窗并处理确认/取消应答。
export function mountConfirmDialog(root: HTMLElement): void {
  const params = new URLSearchParams(window.location.search);
  const requestId = params.get("request_id") ?? "";
  if (requestId.length === 0) {
    root.textContent = t("confirm.missingParams");
    return;
  }
  const client = createHostClient();
  if (client === null) {
    root.textContent = t("confirm.bootMissingBootstrap");
    return;
  }
  const hostClient = client;
  initializeHostLanguage(hostClient, false);
  installDevtoolsButton(hostClient.api, params.get("window_label") ?? "dialog");
  const hostKind = params.get("host_kind");
  const isPresetReopen = hostKind === "preset_reopen";
  const titleParam = params.get("title") ?? "";
  const messageParam = params.get("message") ?? "";
  const confirmParam = params.get("confirm_text");
  const cancelParam = params.get("cancel_text");
  const sourceText =
    params.get("source") ??
    [params.get("workspace_id") ?? "", params.get("plugin_id") ?? ""]
      .filter((item) => item.length > 0)
      .join(" · ");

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
  const confirmButton = createElement(
    "button",
    "rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500",
    "",
  );
  cancelButton.type = "button";
  confirmButton.type = "button";
  buttons.appendChild(cancelButton);
  buttons.appendChild(confirmButton);
  footer.appendChild(buttons);
  const sourceLabel = createElement("p", "max-w-full truncate text-[10px] text-slate-500", "");
  footer.appendChild(sourceLabel);
  root.appendChild(footer);

  const errorBox = createElement("p", "hidden text-[11px] text-rose-600");
  root.appendChild(errorBox);

  // 按当前语言刷新标题、正文、按钮与来源标注。
  function applyTexts(): void {
    title.textContent = isPresetReopen ? t("confirm.presetReopen.title") : titleParam;
    message.textContent = isPresetReopen ? t("confirm.presetReopen.message") : messageParam;
    if (!isPresetReopen && cancelParam !== null && cancelParam.length > 0) {
      cancelButton.textContent = cancelParam;
    } else {
      cancelButton.textContent = t("confirm.defaultCancel");
    }
    if (isPresetReopen) {
      confirmButton.textContent = t("confirm.presetReopen.confirm");
    } else if (confirmParam !== null && confirmParam.length > 0) {
      confirmButton.textContent = confirmParam;
    } else {
      confirmButton.textContent = t("confirm.defaultConfirm");
    }
    sourceLabel.textContent = t("confirm.from", { source: sourceText });
  }
  applyTexts();

  hostClient.api.onPush((event) => {
    if (event === "language-changed") {
      applyTexts();
    }
  });

  let resolved = false;
  async function respond(confirmed: boolean): Promise<void> {
    if (resolved) {
      return;
    }
    resolved = true;
    cancelButton.disabled = true;
    confirmButton.disabled = true;
    try {
      await hostClient.api.confirmRespond(requestId, confirmed);
    } catch (error) {
      errorBox.className = "text-[11px] text-rose-600";
      errorBox.textContent = errorMessage(error);
      resolved = false;
      cancelButton.disabled = false;
      confirmButton.disabled = false;
    }
  }

  cancelButton.addEventListener("click", () => {
    void respond(false);
  });
  confirmButton.addEventListener("click", () => {
    void respond(true);
  });
}
