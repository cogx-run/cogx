// 通知卡窗：展示插件标题/正文与宿主追加的来源标注，点击推送 notify-click，数秒后自动消失。

import { createHostClient } from "@host-api/client";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { createElement } from "@src/ui/dom";
import { installDevtoolsButton } from "@src/ui/devtools";

/// 通知卡自动消失时间（毫秒）。
const AUTO_DISMISS_MS = 6000;

// 挂载通知卡界面并绑定点击与自动消失。
export function mountNotifyCard(root: HTMLElement): void {
  const params = new URLSearchParams(window.location.search);
  const notificationId = params.get("id") ?? "";
  if (notificationId.length === 0) {
    root.textContent = t("notify.missingParams");
    return;
  }
  const client = createHostClient();
  if (client === null) {
    root.textContent = t("notify.bootMissingBootstrap");
    return;
  }
  initializeHostLanguage(client, false);
  installDevtoolsButton(client.api, params.get("window_label") ?? "dialog");
  const hostKind = params.get("host_kind");
  const titleParam = params.get("title") ?? "";
  const body = params.get("body") ?? "";
  const sourceText =
    params.get("source") ??
    [params.get("workspace_id") ?? "", params.get("plugin_id") ?? ""]
      .filter((item) => item.length > 0)
      .join(" · ");

  root.className =
    "flex h-screen w-screen cursor-pointer flex-col justify-between bg-white p-3 text-slate-900";
  const top = createElement("div", "flex flex-col gap-1");
  const titleLine = createElement("p", "truncate text-sm font-semibold text-slate-900", "");
  titleLine.textContent =
    hostKind === "plugin_wake_failed" ? t("notify.pluginWakeFailedTitle") : titleParam;
  top.appendChild(titleLine);
  top.appendChild(createElement("p", "line-clamp-2 text-xs text-slate-600", body));
  root.appendChild(top);
  const sourceLine = createElement(
    "p",
    "truncate text-[10px] text-slate-500",
    t("notify.from", { source: sourceText }),
  );
  root.appendChild(sourceLine);

  client.api.onPush((event) => {
    if (event === "language-changed") {
      if (hostKind === "plugin_wake_failed") {
        titleLine.textContent = t("notify.pluginWakeFailedTitle");
      }
      sourceLine.textContent = t("notify.from", { source: sourceText });
    }
  });

  let finished = false;
  let timer: ReturnType<typeof setTimeout> | null = null;
  async function finish(action: () => Promise<void>): Promise<void> {
    if (finished) {
      return;
    }
    finished = true;
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    try {
      await action();
    } catch (error) {
      console.error("[cogx] notify card action failed", error);
    }
  }

  root.addEventListener("click", () => {
    void finish(async () => {
      await client.api.notifyClick(notificationId);
    });
  });
  timer = setTimeout(() => {
    void finish(async () => {
      await client.api.notifyDismiss(notificationId);
    });
  }, AUTO_DISMISS_MS);
}
