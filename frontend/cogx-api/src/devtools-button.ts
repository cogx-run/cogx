// 插件页面开发工具按钮：每个顶层 Webview 左下角常驻，点击请宿主打开当前 Webview 开发者工具。

import type { PluginTransport } from "@src/transport/types";

/// 在插件页面左下角安装开发工具按钮；仅顶层页面安装，Dock iframe 由工作区主窗按钮覆盖。
export function installDevtoolsButton(transport: PluginTransport, isTop: boolean): void {
  if (!isTop || typeof document === "undefined") {
    return;
  }
  if (document.querySelector("[data-cogx-devtools]") !== null) {
    return;
  }
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = "DevTools";
  button.title = "Open Webview DevTools";
  button.setAttribute("data-cogx-devtools", "true");
  button.style.cssText =
    "position:fixed;left:8px;bottom:8px;z-index:2147483647;padding:4px 8px;font:12px/1.4 system-ui,-apple-system,sans-serif;color:#1e293b;background:#ffffff;border:1px solid #cbd5e1;border-radius:6px;box-shadow:0 1px 3px rgba(15,23,42,0.15);cursor:pointer;";
  button.addEventListener("click", (event) => {
    event.preventDefault();
    event.stopPropagation();
    transport.request("internal.open_devtools", {}).catch((error: unknown) => {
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
