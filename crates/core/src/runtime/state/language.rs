//! 界面语言状态：保存当前语言并向宿主窗口与运行中插件广播语言变化。

use crate::contract::PluginInstanceChangePayload;
use crate::contract::UiLanguage;
use serde_json::json;

use super::CoreRuntime;

impl CoreRuntime {
    /// 当前界面语言；尚未由控制中心写入时为空。
    pub fn current_language(&self) -> Option<UiLanguage> {
        self.settings.get().language
    }

    /// 更新界面语言：先落盘，再向宿主窗口与运行中插件广播 `language.changed`。
    pub fn set_language(&self, language: UiLanguage) -> anyhow::Result<()> {
        self.settings.set_language(language)?;
        self.logger.log_system(
            "info",
            None,
            None,
            "language.update",
            "UPDATED",
            Some(format!("language={}", language.as_str()).as_str()),
        );
        let host_data = json!({ "language": language });
        self.broadcast_host_event(crate::contract::HOST_EVENT_LANGUAGE_CHANGED, host_data);
        let payload = serde_json::to_value(PluginInstanceChangePayload::language(language))
            .unwrap_or_else(|_| json!({}));
        self.broadcast_plugin_event("instance-change", payload);
        Ok(())
    }
}
