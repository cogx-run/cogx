// 宿主页面语言运行时：控制中心负责首次读取/写入语言，所有窗口监听 language-changed。
// navigator.language 兜底与 ui.set_language 只在控制中心调用；其他窗口只消费 Rust 下发的语言。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import type { HostClient } from "@cogx/ui-api/client";
import {
  applyLanguage,
  buildUiLabels,
  currentLanguage,
  detectNavigatorLanguage,
  isUiLanguage,
} from "@src/i18n";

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

/// 下发当前语言的原生界面文案（托盘菜单与 Rust 窗口标题）。
export async function pushUiLabels(client: HostClient, language: UiLanguage): Promise<void> {
  try {
    await client.api.ui.labels.set(buildUiLabels(language));
  } catch (error) {
    console.warn("[cogx] failed to push ui labels", error);
  }
}

// 监听宿主 language-changed 推送并更新全局语言状态。
function bindLanguagePush(client: HostClient): void {
  client.api.onPush((event, data) => {
    if (event !== "language-changed") {
      return;
    }
    const language = parseLanguagePayload(data);
    if (language !== null) {
      applyLanguage(language);
    }
  });
}

/// 控制中心语言初始化：查询 Rust 存储值，为空时按浏览器语言写入并广播给其他窗口与插件。
export async function initializeControlLanguage(client: HostClient): Promise<UiLanguage> {
  let language = await client.api.ui.language.get();
  if (language === null) {
    language = await client.api.ui.language.set(detectNavigatorLanguage());
  }
  applyLanguage(language);
  bindLanguagePush(client);
  await pushUiLabels(client, language);
  return language;
}

/// 控制中心切换语言：写入 Rust 存储并同步本地 Vue/原生文案。
export async function switchLanguage(
  client: HostClient,
  language: UiLanguage,
): Promise<UiLanguage> {
  const next = await client.api.ui.language.set(language);
  applyLanguage(next);
  await pushUiLabels(client, next);
  return next;
}

/// 非控制中心窗口初始化：读取引导数据里的存储语言，空值保持当前语言等待控制中心广播。
/// pushLabels 为 true 且存储语言非空时，顺带下发一份原生文案，保证控制中心未打开时托盘也已本地化。
export function initializeHostLanguage(client: HostClient, pushLabels = true): UiLanguage {
  const language = client.bootstrap.language ?? currentLanguage.value;
  applyLanguage(language);
  bindLanguagePush(client);
  if (pushLabels && client.bootstrap.language !== null) {
    void pushUiLabels(client, language);
  }
  return language;
}
