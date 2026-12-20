// 宿主页引导数据解析：只接受服务端注入的 host 角色数据。

import type { HostBootstrap } from "@shared/types/HostBootstrap";

// 解析可选界面语言字段：只接受 zh-cn 与 en，空值或非法值统一视为 null。
function parseLanguage(value: unknown): "zh-cn" | "en" | null {
  if (value === "zh-cn" || value === "en") {
    return value;
  }
  return null;
}

// 校验并解析引导 JSON；角色不符或字段缺失返回 null。
export function parseHostBootstrap(raw: string): HostBootstrap | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return null;
  }
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    return null;
  }
  const record = parsed as Record<string, unknown>;
  if (record["role"] !== "host") {
    return null;
  }
  const token = record["token"];
  const wsUrl = record["ws_url"];
  if (typeof token !== "string" || token.length === 0) {
    return null;
  }
  if (typeof wsUrl !== "string" || wsUrl.length === 0) {
    return null;
  }
  const language = parseLanguage(record["language"]);
  return { role: "host", token, ws_url: wsUrl, language };
}

// 从页面里的 `#cogx-bootstrap` 脚本读取并解析引导数据。
export function readHostBootstrap(): HostBootstrap | null {
  const element = document.getElementById("cogx-bootstrap");
  if (element === null || !(element instanceof HTMLScriptElement)) {
    return null;
  }
  return parseHostBootstrap(element.textContent ?? "");
}
