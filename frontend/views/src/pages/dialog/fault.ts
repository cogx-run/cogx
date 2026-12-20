// 故障弹窗：展示插件故障原因，提供重启插件、终止运行、按误报忽略与后续诊断入口。

import type { PluginFaultAction } from "@shared/types/PluginFaultAction";
import { createHostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { createElement } from "@src/ui/dom";
import { installDevtoolsButton } from "@src/ui/devtools";

// 挂载故障弹窗并绑定处理动作按钮。
export function mountFaultDialog(root: HTMLElement): void {
  const params = new URLSearchParams(window.location.search);
  const faultId = params.get("fault_id") ?? "";
  if (faultId.length === 0) {
    root.textContent = "故障参数缺失";
    return;
  }
  const client = createHostClient();
  if (client === null) {
    root.textContent = "故障窗初始化失败：缺少宿主引导数据。";
    return;
  }
  const hostClient = client;
  installDevtoolsButton(hostClient.api, params.get("window_label") ?? "dialog");
  const title = params.get("title") ?? "插件运行异常";
  const message = params.get("message") ?? "";
  const sourceText = params.get("source") ?? "";

  root.className =
    "flex h-screen w-screen flex-col justify-between gap-3 bg-white p-4 text-slate-900";
  const content = createElement("div", "flex min-h-0 flex-1 flex-col gap-2");
  content.appendChild(createElement("h1", "text-sm font-semibold text-slate-900", title));
  content.appendChild(
    createElement("p", "whitespace-pre-wrap break-words text-xs text-slate-600", message),
  );
  root.appendChild(content);

  const footer = createElement("div", "flex flex-col items-end gap-2");
  const buttons = createElement("div", "flex flex-wrap items-center justify-end gap-2");

  const restartButton = createElement(
    "button",
    "rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500",
    "重启插件",
  );
  const terminateButton = createElement(
    "button",
    "rounded border border-rose-300 bg-white px-3 py-1 text-xs text-rose-600 hover:bg-rose-50",
    "终止插件运行",
  );
  const dismissButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-3 py-1 text-xs text-slate-700 hover:border-slate-400",
    "这属于误报",
  );
  const feedbackButton = createElement(
    "button",
    "cursor-not-allowed rounded border border-slate-200 bg-slate-100 px-3 py-1 text-xs text-slate-400",
    "反馈并上传日志",
  );
  const actionButtons = [restartButton, terminateButton, dismissButton, feedbackButton];
  for (const button of actionButtons) {
    button.type = "button";
  }
  feedbackButton.disabled = true;
  feedbackButton.title = "诊断包功能后续提供";
  buttons.appendChild(restartButton);
  buttons.appendChild(terminateButton);
  buttons.appendChild(dismissButton);
  buttons.appendChild(feedbackButton);
  footer.appendChild(buttons);
  if (sourceText.length > 0) {
    footer.appendChild(
      createElement("p", "max-w-full truncate text-[10px] text-slate-500", `来自 ${sourceText}`),
    );
  }
  root.appendChild(footer);

  const errorBox = createElement("p", "hidden text-[11px] text-rose-600");
  root.appendChild(errorBox);

  let pending = false;
  async function respond(action: PluginFaultAction): Promise<void> {
    if (pending) {
      return;
    }
    pending = true;
    for (const button of actionButtons) {
      button.disabled = true;
    }
    try {
      await hostClient.api.resolvePluginFault(faultId, action);
    } catch (error) {
      errorBox.className = "text-[11px] text-rose-600";
      errorBox.textContent = errorMessage(error);
      pending = false;
      for (const button of actionButtons) {
        button.disabled = false;
      }
      feedbackButton.disabled = true;
    }
  }

  restartButton.addEventListener("click", () => {
    void respond("restart");
  });
  terminateButton.addEventListener("click", () => {
    void respond("terminate");
  });
  dismissButton.addEventListener("click", () => {
    void respond("dismiss");
  });
}
