//! 全局设置存储：`~/.cogx_global/settings.json` 的读取、默认值回退与原子写回。
//!
//! 缺失或损坏统一按默认设置处理并记录警告；写入先落盘成功再替换内存。

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::contract::GlobalSettings;
use crate::contract::StartupMode;
use crate::error::CogxError;
use crate::file::write_json_atomic;

/// 全局设置存储：把设置文件路径与内存镜像收在一处。
#[derive(Debug)]
pub struct GlobalSettingsStore {
    /// `settings.json` 的落盘路径。
    path: PathBuf,
    /// 当前设置的内存镜像。
    settings: Mutex<GlobalSettings>,
    /// 加载阶段发现损坏时的警告文本，供上层记日志。
    load_warning: Option<String>,
}

impl GlobalSettingsStore {
    /// 从磁盘加载全局设置；文件缺失按默认值处理，损坏时回退默认并记录警告。
    pub fn load(path: PathBuf) -> Self {
        let mut load_warning: Option<String> = None;
        let settings = match fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<GlobalSettings>(&raw) {
                Ok(value) => value,
                Err(error) => {
                    load_warning = Some(format!(
                        "global settings is corrupted {}: {error}",
                        path.display()
                    ));
                    GlobalSettings::default()
                }
            },
            Err(error) if error.kind() == ErrorKind::NotFound => GlobalSettings::default(),
            Err(error) => {
                load_warning = Some(format!(
                    "failed to read global settings {}: {error}",
                    path.display()
                ));
                GlobalSettings::default()
            }
        };
        Self {
            path,
            settings: Mutex::new(settings),
            load_warning,
        }
    }

    /// 设置文件在磁盘上的位置。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 加载阶段产生的警告文本，供上层记日志。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 读取当前设置快照。
    pub fn get(&self) -> GlobalSettings {
        let guard = match self.settings.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.clone()
    }

    /// 更新设置：未提供的字段保持不变；原子写盘成功后替换内存镜像。
    pub fn update(
        &self,
        startup_mode: Option<StartupMode>,
        batch_startup_enabled: Option<bool>,
    ) -> anyhow::Result<GlobalSettings> {
        let mut guard = match self.settings.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut next = guard.clone();
        if let Some(mode) = startup_mode {
            next.startup_mode = mode;
        }
        if let Some(enabled) = batch_startup_enabled {
            next.batch_startup_enabled = enabled;
        }
        if next == *guard {
            return Ok(next);
        }
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(error) = fs::create_dir_all(parent)
        {
            return Err(CogxError::internal(format!(
                "failed to create settings directory {}: {error}",
                parent.display()
            ))
            .into());
        }
        write_json_atomic(&self.path, &next)?;
        *guard = next.clone();
        Ok(next)
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::GlobalSettingsStore;
    use crate::contract::GlobalSettings;
    use crate::contract::StartupMode;
    use crate::test_support::create_temp_root;
    use std::fs;

    // 覆盖：缺失文件落默认设置且无警告，更新后落盘可被新实例读回。
    #[test]
    fn loads_defaults_and_persists_updates() -> anyhow::Result<()> {
        let root = create_temp_root("settings-update")?;
        let path = root.join("settings.json");
        let store = GlobalSettingsStore::load(path.clone());
        assert_eq!(store.get(), GlobalSettings::default());
        assert!(store.load_warning().is_none());

        let updated = store.update(Some(StartupMode::OpenControlCenter), Some(false))?;
        assert_eq!(updated.startup_mode, StartupMode::OpenControlCenter);
        assert!(!updated.batch_startup_enabled);

        let reloaded = GlobalSettingsStore::load(path.clone());
        assert_eq!(reloaded.get(), updated);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：损坏文件回退默认设置并给出加载警告。
    #[test]
    fn corrupted_file_falls_back_to_defaults_with_warning() -> anyhow::Result<()> {
        let root = create_temp_root("settings-corrupted")?;
        let path = root.join("settings.json");
        fs::write(&path, "{broken")?;
        let store = GlobalSettingsStore::load(path);
        assert_eq!(store.get(), GlobalSettings::default());
        assert!(
            store
                .load_warning()
                .unwrap_or_default()
                .contains("corrupted")
        );
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
