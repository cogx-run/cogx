// 宿主页面语言运行时：所有宿主窗口统一通过 ui-api 读取当前设置的语言，并监听 language-changed。
// 语言由 Rust 在启动时按系统 locale 初始化并写入 settings.json，这里不读取 WebView 语言。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import type { HostClient } from "@cogx/ui-api";
import { createHostEventCenter } from "@src/data/events";
import { applyLanguage, isUiLanguage } from "@src/i18n";

const boundClients = new WeakSet<HostClient>();

// 从推送载荷里取出合法语言代码。
function parseLanguagePayload(data: JsonValue): UiLanguage | null {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return null;
  }
  const value = (data as Record<string, unknown>)["language"];
  if (isUiLanguage(value)) {
    return value;
  }
  return null;
}

// 监听宿主 language-changed 推送并更新全局语言状态；同一客户端只绑定一次。
function bindLanguagePush(client: HostClient): void {
  if (boundClients.has(client)) {
    return;
  }
  boundClients.add(client);
  createHostEventCenter(client).subscribe("language-changed", (_event, data) => {
    const language = parseLanguagePayload(data);
    if (language !== null) {
      applyLanguage(language);
    }
  });
}

// 通过 ui-api 读取当前设置的语言并绑定后续推送；控制中心与其他宿主窗口共用这一入口。
async function loadLanguage(client: HostClient): Promise<UiLanguage> {
  const result = await client.api.ui.language.get();
  applyLanguage(result.language);
  bindLanguagePush(client);
  return result.language;
}

/// 控制中心语言初始化：通过 ui-api 读取当前语言并监听后续变化。
export async function initializeControlLanguage(client: HostClient): Promise<UiLanguage> {
  return loadLanguage(client);
}

/// 控制中心切换语言：写入 Rust 存储并同步本地 Vue/原生文案。
export async function switchLanguage(
  client: HostClient,
  language: UiLanguage,
): Promise<UiLanguage> {
  const result = await client.api.ui.language.set({ language });
  applyLanguage(result.language);
  return result.language;
}

/// 非控制中心窗口初始化：同样通过 ui-api 读取当前语言，不读取 WebView 语言。
export async function initializeHostLanguage(client: HostClient): Promise<UiLanguage> {
  return loadLanguage(client);
}
