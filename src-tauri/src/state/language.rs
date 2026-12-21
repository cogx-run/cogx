//! 界面语言与原生文案状态：保存当前语言、广播语言变化并下发界面文案。

use cogx_core::contract::UiLabels;
use cogx_core::contract::UiLanguage;
use serde_json::json;

use super::ServerState;

impl ServerState {
    /// 当前界面语言；尚未由控制中心写入时为空。
    pub fn current_language(&self) -> Option<UiLanguage> {
        self.settings.get().language
    }

    /// 更新界面语言：先落盘，再向宿主窗口与运行中插件广播 `language-changed`。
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
        self.broadcast_host_event("language-changed", host_data);
        self.broadcast_plugin_event(
            "instance-change",
            json!({ "changes": ["language"], "language": language }),
        );
        Ok(())
    }

    /// 读取前端下发的原生界面文案当前快照。
    pub fn ui_labels(&self) -> UiLabels {
        let guard = self
            .ui_labels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.clone()
    }

    /// 保存前端下发的原生界面文案。
    pub fn set_ui_labels(&self, labels: UiLabels) {
        let mut guard = self
            .ui_labels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = labels;
    }
}
