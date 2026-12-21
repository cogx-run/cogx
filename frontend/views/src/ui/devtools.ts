// 宿主页面开发工具按钮：每个 Webview 左下角常驻，点击请求宿主打开当前 Webview 开发人员工具。

import type { HostApi } from "@host-api/host-types";
import { t } from "@src/i18n";

let installed = false;

/// 在当前宿主页面左下角安装开发工具按钮；windowLabel 为当前 Tauri 窗口标签。
export function installDevtoolsButton(api: HostApi, windowLabel: string): void {
  if (installed || typeof document === "undefined") {
    return;
  }
  installed = true;
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = t("devtools.label");
  button.title = t("devtools.title");
  button.setAttribute("data-cogx-devtools", "true");
  window.addEventListener("cogx-language-changed", () => {
    button.textContent = t("devtools.label");
    button.title = t("devtools.title");
  });
  button.style.cssText =
    "position:fixed;left:8px;bottom:8px;z-index:2147483647;padding:4px 8px;font:12px/1.4 system-ui,-apple-system,sans-serif;color:#1e293b;background:#ffffff;border:1px solid #cbd5e1;border-radius:6px;box-shadow:0 1px 3px rgba(15,23,42,0.15);cursor:pointer;";
  button.addEventListener("click", (event) => {
    event.preventDefault();
    event.stopPropagation();
    api.openDevtools(windowLabel).catch((error: unknown) => {
      console.error("[cogx] failed to open devtools", error);
    });
  });
  const attach = (): void => {
    if (document.body !== null && !document.body.contains(button)) {
      document.body.appendChild(button);
    }
  };
  if (document.body !== null) {
    attach();
  } else {
    document.addEventListener("DOMContentLoaded", attach, { once: true });
  }
}
