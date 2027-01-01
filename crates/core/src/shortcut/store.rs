//! 快捷键绑定存储：`~/.cogx_global/shortcuts.json` 的读取、校验、落盘与内存镜像。

use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use super::accelerator::ShortcutError;
use super::accelerator::validate_bindings;
use super::catalog::default_in_app_bindings;
use crate::contract::ShortcutBinding;
use crate::contract::ShortcutScope;
use crate::file::load_json_or_default;
use crate::file::write_json_atomic;

/// `shortcuts.json` 的落盘结构。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
struct ShortcutFile {
    /// 文件版本号，当前为 1。
    #[serde(default = "default_version")]
    version: u32,
    /// 全局快捷键行。
    #[serde(default)]
    global: Vec<ShortcutBinding>,
    /// 应用内快捷键行。
    #[serde(default)]
    in_app: Vec<ShortcutBinding>,
}

// 默认文件版本。
fn default_version() -> u32 {
    1
}

impl ShortcutFile {
    // 新建文件时的初始内容：全局为空，应用内带预置行。
    fn with_defaults() -> Self {
        Self {
            version: 1,
            global: Vec::new(),
            in_app: default_in_app_bindings(),
        }
    }
}

/// 快捷键绑定存储：只由 Core 单线程访问（外层由 `CoreRuntime` 的互斥锁保护），写盘成功后再替换内存。
pub struct ShortcutStore {
    /// `shortcuts.json` 的落盘路径。
    path: PathBuf,
    /// 当前绑定镜像。
    data: ShortcutFile,
    /// 加载阶段发现损坏或读取失败时的警告文本。
    load_warning: Option<String>,
}

impl ShortcutStore {
    /// 从磁盘加载绑定；文件缺失或损坏时回退默认值并记录警告。
    pub fn load(path: PathBuf) -> Self {
        let existed = path.exists();
        let (mut data, warning) = load_json_or_default::<ShortcutFile>(&path, "shortcut bindings");
        let load_warning = if !existed || warning.is_some() {
            data = ShortcutFile::with_defaults();
            warning
        } else {
            data.version = 1;
            None
        };
        Self {
            path,
            data,
            load_warning,
        }
    }

    /// 绑定文件路径。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 加载阶段的警告文本。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 当前全局绑定行快照。
    pub fn global(&self) -> Vec<ShortcutBinding> {
        self.data.global.clone()
    }

    /// 当前应用内绑定行快照。
    pub fn in_app(&self) -> Vec<ShortcutBinding> {
        self.data.in_app.clone()
    }

    /// 启用的全局绑定行：供宿主注册系统热键；未绑定组合键或没有事件的行不参与注册。
    pub fn enabled_global(&self) -> Vec<ShortcutBinding> {
        self.data
            .global
            .iter()
            .filter(|binding| {
                binding.enabled
                    && !binding.accelerator.trim().is_empty()
                    && !binding.events.is_empty()
            })
            .cloned()
            .collect()
    }

    /// 更新绑定：传了哪组就整组替换哪组；校验通过并落盘成功后才替换内存。
    pub fn update(
        &mut self,
        global: Option<Vec<ShortcutBinding>>,
        in_app: Option<Vec<ShortcutBinding>>,
        allowed_global: &HashSet<String>,
        allowed_in_app: &HashSet<String>,
    ) -> anyhow::Result<()> {
        if global.is_none() && in_app.is_none() {
            return Err(ShortcutError::Invalid(
                "at least one shortcut group is required".to_string(),
            )
            .into_cogx_error()
            .into());
        }
        let mut next = self.data.clone();
        if let Some(rows) = global {
            next.global = validate_bindings(ShortcutScope::Global, rows, allowed_global)
                .map_err(ShortcutError::into_cogx_error)?;
        }
        if let Some(rows) = in_app {
            next.in_app = validate_bindings(ShortcutScope::InApp, rows, allowed_in_app)
                .map_err(ShortcutError::into_cogx_error)?;
        }
        next.version = default_version();
        write_json_atomic(&self.path, &next)?;
        self.data = next;
        Ok(())
    }

    /// 恢复默认：全局清空、应用内恢复预置行；先落盘再替换内存。
    pub fn reset(&mut self) -> anyhow::Result<()> {
        let next = ShortcutFile::with_defaults();
        write_json_atomic(&self.path, &next)?;
        self.data = next;
        Ok(())
    }
}
