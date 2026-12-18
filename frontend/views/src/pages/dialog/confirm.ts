// 确认浮窗：展示插件决定的标题/正文/按钮文字，右下角固定显示插件来源，返回用户选择。

import { createHostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { createElement } from "@src/ui/dom";
import { installDevtoolsButton } from "@src/ui/devtools";

// 挂载确认浮窗并处理确认/取消应答。
export function mountConfirmDialog(root: HTMLElement): void {
  const params = new URLSearchParams(window.location.search);
  const requestId = params.get("request_id") ?? "";
  if (requestId.length === 0) {
    root.textContent = "确认参数缺失";
    return;
  }
  const client = createHostClient();
  if (client === null) {
    root.textContent = "确认窗初始化失败：缺少宿主引导数据。";
    return;
  }
  const hostClient = client;
  installDevtoolsButton(hostClient.api, params.get("window_label") ?? "dialog");
  const title = params.get("title") ?? "";
  const message = params.get("message") ?? "";
  const confirmText = params.get("confirm_text") || "确定";
  const cancelText = params.get("cancel_text") || "取消";
  const sourceText =
    params.get("source") ??
    [params.get("workspace_id") ?? "", params.get("plugin_id") ?? ""]
      .filter((item) => item.length > 0)
      .join(" · ");

  root.className =
    "flex h-screen w-screen flex-col justify-between gap-3 bg-white p-4 text-slate-900";
  const content = createElement("div", "flex min-h-0 flex-1 flex-col gap-2");
  content.appendChild(createElement("h1", "text-sm font-semibold text-slate-900", title));
  content.appendChild(
    createElement("p", "whitespace-pre-wrap break-words text-xs text-slate-600", message),
  );
  root.appendChild(content);

  const footer = createElement("div", "flex flex-col items-end gap-2");
  const buttons = createElement("div", "flex items-center gap-2");
  const cancelButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-3 py-1 text-xs text-slate-700 hover:border-slate-400",
    cancelText,
  );
  const confirmButton = createElement(
    "button",
    "rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500",
    confirmText,
  );
  cancelButton.type = "button";
  confirmButton.type = "button";
  buttons.appendChild(cancelButton);
  buttons.appendChild(confirmButton);
  footer.appendChild(buttons);
  const sourceLabel = createElement(
    "p",
    "max-w-full truncate text-[10px] text-slate-500",
    `来自 ${sourceText}`,
  );
  footer.appendChild(sourceLabel);
  root.appendChild(footer);

  const errorBox = createElement("p", "hidden text-[11px] text-rose-600");
  root.appendChild(errorBox);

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
