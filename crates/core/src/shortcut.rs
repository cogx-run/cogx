//! 快捷键：组合键归一化与校验、可绑定事件静态目录、绑定存储 `~/.cogx_global/shortcuts.json`。
//!
//! 只存用户当前绑定；读取缺失或损坏时回退默认值（全局为空、应用内为工作区主窗预置行）；
//! 更新先校验整组再原子写盘，写盘成功后才替换内存镜像。
//!
//! 模块按职责拆分：`accelerator` 负责组合键规则，`catalog` 负责事件目录，`store` 负责落盘与内存镜像。

mod accelerator;
mod catalog;
mod store;

pub use accelerator::MAX_ACCELERATOR_LEN;
pub use accelerator::MAX_BINDINGS_PER_SCOPE;
pub use accelerator::MAX_EVENTS_PER_BINDING;
pub use accelerator::ShortcutError;
pub use accelerator::ShortcutPlatform;
pub use accelerator::normalize_accelerator;
pub use accelerator::validate_accelerator;
pub use accelerator::validate_bindings;
pub use catalog::SHORTCUT_EVENT_SPECS;
pub use catalog::ShortcutEventSpec;
pub use catalog::default_in_app_bindings;
pub use catalog::parse_plugin_event_id;
pub use catalog::plugin_event_id;
pub use catalog::static_event_ids;
pub use catalog::static_event_views;
pub use store::ShortcutStore;

#[cfg(test)]
use accelerator::validate_accelerator_for;
#[cfg(test)]
use accelerator::validate_bindings_for;

#[cfg(test)]
mod tests;
