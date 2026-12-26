// 宿主页 vue-i18n 装配：创建实例并跟随全局当前语言切换。

import { watch } from "vue";
import type { App } from "vue";
import { createI18n } from "vue-i18n";
import { currentLanguage, i18nMessages } from "@src/i18n";

/// 把 vue-i18n 安装到 Vue 应用；全局语言变化时自动同步 locale。
export function installVueI18n(app: App): void {
  const i18n = createI18n({
    legacy: false,
    locale: currentLanguage.value,
    fallbackLocale: "en",
    messages: i18nMessages,
  });
  watch(currentLanguage, (language) => {
    i18n.global.locale.value = language;
  });
  app.use(i18n);
}
