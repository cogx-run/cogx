// 故障弹窗：按语言字典生成故障标题与说明，提供重启插件、终止运行、按误报忽略与后续诊断入口。

import type { PluginFaultAction } from "@shared/types/PluginFaultAction";
import { createHostClient } from "@host-api/client";
import { errorMessage } from "@host-api/error";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { createElement } from "@src/ui/dom";
import { installDevtoolsButton } from "@src/ui/devtools";

// 按故障类型与原始诊断信息生成本地化标题与说明；未知类型回退默认标题与原始信息。
function faultTexts(
  kind: string,
  pluginId: string,
  detail: string,
): { title: string; description: string } {
  const titleKey = `fault.kinds.${kind}.title`;
  const descKey = `fault.kinds.${kind}.description`;
  const fallbackTitle = t("fault.defaultTitle");
  return {
    title: t(titleKey, undefined, fallbackTitle),
    description: t(
      descKey,
      { plugin: pluginId, detail },
      detail.length > 0 ? detail : fallbackTitle,
    ),
  };
}

// 挂载故障弹窗并绑定处理动作按钮。
export function mountFaultDialog(root: HTMLElement): void {
  const params = new URLSearchParams(window.location.search);
  const faultId = params.get("fault_id") ?? "";
  if (faultId.length === 0) {
    root.textContent = t("fault.missingParams");
    return;
  }
  const client = createHostClient();
  if (client === null) {
    root.textContent = t("fault.bootMissingBootstrap");
    return;
  }
  const hostClient = client;
  initializeHostLanguage(hostClient, false);
  installDevtoolsButton(hostClient.api, params.get("window_label") ?? "dialog");
  const kind = params.get("kind") ?? "";
  const pluginId = params.get("plugin_id") ?? "";
  const detail = params.get("message") ?? "";
  const sourceText = params.get("source") ?? "";

  root.className =
    "flex h-screen w-screen flex-col justify-between gap-3 bg-white p-4 text-slate-900";
  const content = createElement("div", "flex min-h-0 flex-1 flex-col gap-2");
  const heading = createElement("h1", "text-sm font-semibold text-slate-900");
  const description = createElement("p", "whitespace-pre-wrap break-words text-xs text-slate-600");
  content.appendChild(heading);
  content.appendChild(description);
  root.appendChild(content);

  const footer = createElement("div", "flex flex-col items-end gap-2");
  const buttons = createElement("div", "flex flex-wrap items-center justify-end gap-2");

  const restartButton = createElement(
    "button",
    "rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500",
  );
  const terminateButton = createElement(
    "button",
    "rounded border border-rose-300 bg-white px-3 py-1 text-xs text-rose-600 hover:bg-rose-50",
  );
  const dismissButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-3 py-1 text-xs text-slate-700 hover:border-slate-400",
  );
  const feedbackButton = createElement(
    "button",
    "cursor-not-allowed rounded border border-slate-200 bg-slate-100 px-3 py-1 text-xs text-slate-400",
  );
  const actionButtons = [restartButton, terminateButton, dismissButton, feedbackButton];
  for (const button of actionButtons) {
    button.type = "button";
  }
  feedbackButton.disabled = true;
  buttons.appendChild(restartButton);
  buttons.appendChild(terminateButton);
  buttons.appendChild(dismissButton);
  buttons.appendChild(feedbackButton);
  footer.appendChild(buttons);
  const sourceLine = createElement("p", "max-w-full truncate text-[10px] text-slate-500");
  if (sourceText.length > 0) {
    footer.appendChild(sourceLine);
  }
  root.appendChild(footer);

  const errorBox = createElement("p", "hidden text-[11px] text-rose-600");
  root.appendChild(errorBox);

  // 按当前语言刷新标题、说明、按钮与来源标注。
  function applyTexts(): void {
    const texts = faultTexts(kind, pluginId, detail);
    heading.textContent = texts.title;
    description.textContent = texts.description;
    restartButton.textContent = t("fault.restart");
    terminateButton.textContent = t("fault.terminate");
    dismissButton.textContent = t("fault.dismiss");
    feedbackButton.textContent = t("fault.feedback");
    feedbackButton.title = t("fault.feedbackTitle");
    if (sourceText.length > 0) {
      sourceLine.textContent = t("fault.from", { source: sourceText });
    }
  }
  applyTexts();

  hostClient.api.onPush((event) => {
    if (event === "language-changed") {
      applyTexts();
    }
  });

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
