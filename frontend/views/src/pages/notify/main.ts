// 通知卡窗入口：展示插件标题/正文与宿主追加的来源标注，点击推送 notify-click，数秒后自动消失。

import "../../style/globals.css";
import { createHostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { createElement, installContextMenuGuard, requireRoot } from "@src/ui/dom";

/// 通知卡自动消失时间（毫秒）。
const AUTO_DISMISS_MS = 6000;

// 挂载通知卡界面并绑定点击与自动消失。
function mountNotifyCard(root: HTMLElement): void {
  const params = new URLSearchParams(window.location.search);
  const notificationId = params.get("id") ?? "";
  if (notificationId.length === 0) {
    root.textContent = "通知参数缺失";
    return;
  }
  const client = createHostClient();
  if (client === null) {
    root.textContent = "通知初始化失败：缺少宿主引导数据。";
    return;
  }
  const title = params.get("title") ?? "";
  const body = params.get("body") ?? "";
  const sourceText =
    params.get("source") ??
    [params.get("workspace_id") ?? "", params.get("plugin_id") ?? ""]
      .filter((item) => item.length > 0)
      .join(" · ");

  root.className =
    "flex h-screen w-screen cursor-pointer flex-col justify-between bg-slate-900 p-3 text-slate-100";
  const top = createElement("div", "flex flex-col gap-1");
  top.appendChild(createElement("p", "truncate text-sm font-semibold", title));
  top.appendChild(createElement("p", "line-clamp-2 text-xs text-slate-300", body));
  root.appendChild(top);
  root.appendChild(createElement("p", "truncate text-[10px] text-slate-500", `来自 ${sourceText}`));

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

try {
  installContextMenuGuard();
  const root = requireRoot();
  mountNotifyCard(root);
} catch (error) {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = `CogX 通知启动失败：${errorMessage(error)}`;
  }
  console.error("[cogx] notify boot failed", error);
}
