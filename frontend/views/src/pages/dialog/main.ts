// 确认浮窗入口：展示插件决定的标题/正文/按钮文字，右下角固定显示插件来源，返回用户选择。

import "../../style/globals.css";
import { createHostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { createElement, installContextMenuGuard, requireRoot } from "@src/ui/dom";

// 挂载确认浮窗并处理确认/取消应答。
function mountConfirmDialog(root: HTMLElement): void {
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
    "flex h-screen w-screen flex-col justify-between gap-3 bg-slate-950 p-4 text-slate-100";
  const content = createElement("div", "flex min-h-0 flex-1 flex-col gap-2");
  content.appendChild(createElement("h1", "text-sm font-semibold", title));
  content.appendChild(
    createElement("p", "whitespace-pre-wrap break-words text-xs text-slate-300", message),
  );
  root.appendChild(content);

  const footer = createElement("div", "flex flex-col items-end gap-2");
  const buttons = createElement("div", "flex items-center gap-2");
  const cancelButton = createElement(
    "button",
    "rounded border border-slate-700 px-3 py-1 text-xs hover:border-slate-500",
    cancelText,
  );
  const confirmButton = createElement(
    "button",
    "rounded bg-sky-600 px-3 py-1 text-xs font-medium hover:bg-sky-500",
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

  const errorBox = createElement("p", "hidden text-[11px] text-rose-300");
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
      errorBox.className = "text-[11px] text-rose-300";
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

try {
  installContextMenuGuard();
  const root = requireRoot();
  mountConfirmDialog(root);
} catch (error) {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = `CogX 确认窗启动失败：${errorMessage(error)}`;
  }
  console.error("[cogx] dialog boot failed", error);
}
