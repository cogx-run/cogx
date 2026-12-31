//! 窗口层共享上下文：服务状态、Solo 运行态缓存、窗口代际与后台 Core 任务提交。

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use tauri::AppHandle;
use tauri::Manager;

use crate::state::ServerState;

use super::solo;
use super::solo::SoloWindowCache;

/// 窗口层共享上下文：端口、服务状态与 Solo 窗口运行态缓存。
pub struct WindowContext {
    /// 本地服务端口。
    pub port: u16,
    /// 服务端共享状态；Solo 窗口运行态也存放在其中的内存令牌表条目里。
    pub server: Arc<ServerState>,
    /// 窗口层独占的 Solo/Weblet 运行态与几何缓存，不依赖令牌即可读写。
    solo_windows: SoloWindowCache,
    /// 壁纸窗口标签对应的当前代际，用于忽略旧窗口销毁事件。
    wallpaper_generations: Mutex<HashMap<String, u64>>,
    /// 壁纸窗口代际自增计数器。
    wallpaper_generation_counter: AtomicU64,
    /// 独立分屏预设窗口标签对应的当前代际，用于忽略旧窗口销毁事件。
    preset_generations: Mutex<HashMap<String, u64>>,
    /// 独立分屏预设窗口代际自增计数器。
    preset_generation_counter: AtomicU64,
    /// 关闭中旧 Solo 窗口销毁后需要补建的窗口请求：标签 -> (端口, 请求)。
    pending_solo_opens: Mutex<HashMap<String, (u16, solo::SoloOpenRequest)>>,
    /// 当前已注册的全局快捷键：系统热键 id -> 触发的事件标识列表。
    global_shortcuts: Mutex<Vec<(u32, Vec<String>)>>,
}

impl WindowContext {
    /// 创建窗口上下文；由 `lib.rs` 启动后托管给 Tauri。
    pub fn new(port: u16, server: Arc<ServerState>) -> Self {
        Self {
            port,
            server,
            solo_windows: SoloWindowCache::default(),
            wallpaper_generations: Mutex::new(HashMap::new()),
            wallpaper_generation_counter: AtomicU64::new(0),
            preset_generations: Mutex::new(HashMap::new()),
            preset_generation_counter: AtomicU64::new(0),
            pending_solo_opens: Mutex::new(HashMap::new()),
            global_shortcuts: Mutex::new(Vec::new()),
        }
    }

    /// 读取 Solo/Weblet 窗口运行态缓存。
    pub(crate) fn solo_windows(&self) -> &SoloWindowCache {
        &self.solo_windows
    }

    /// 为壁纸窗口标签分配新代际并记录。
    pub(crate) fn next_wallpaper_generation(&self, label: &str) -> u64 {
        let generation = self
            .wallpaper_generation_counter
            .fetch_add(1, Ordering::SeqCst)
            + 1;
        {
            let mut guard = cogx_core::lock_recover(&self.wallpaper_generations);
            guard.insert(label.to_string(), generation);
        }
        generation
    }

    /// 判断壁纸窗口标签的销毁事件是否仍属于当前代际；匹配时清理记录。
    pub(crate) fn consume_wallpaper_generation(&self, label: &str, generation: u64) -> bool {
        let mut guard = cogx_core::lock_recover(&self.wallpaper_generations);
        if guard.get(label).copied() == Some(generation) {
            guard.remove(label);
            return true;
        }
        false
    }

    /// 为独立分屏预设窗口标签分配新代际并记录。
    pub(crate) fn next_preset_generation(&self, label: &str) -> u64 {
        let generation = self
            .preset_generation_counter
            .fetch_add(1, Ordering::SeqCst)
            + 1;
        {
            let mut guard = cogx_core::lock_recover(&self.preset_generations);
            guard.insert(label.to_string(), generation);
        }
        generation
    }

    /// 判断独立分屏预设窗口标签的销毁事件是否仍属于当前代际；匹配时清理记录。
    pub(crate) fn consume_preset_generation(&self, label: &str, generation: u64) -> bool {
        let mut guard = cogx_core::lock_recover(&self.preset_generations);
        if guard.get(label).copied() == Some(generation) {
            guard.remove(label);
            return true;
        }
        false
    }

    /// 记录关闭中的旧 Solo 窗口销毁后需要补建的请求。
    pub(crate) fn set_pending_solo_open(
        &self,
        label: &str,
        port: u16,
        request: solo::SoloOpenRequest,
    ) {
        let mut guard = cogx_core::lock_recover(&self.pending_solo_opens);
        guard.insert(label.to_string(), (port, request));
    }

    /// 记录当前已注册的全局快捷键与对应事件列表；由快捷键同步流程整体替换。
    pub(crate) fn set_global_shortcuts(&self, entries: Vec<(u32, Vec<String>)>) {
        let mut guard = cogx_core::lock_recover(&self.global_shortcuts);
        *guard = entries;
    }

    /// 按系统热键 id 查当前应触发的事件列表；未注册时返回空列表。
    pub(crate) fn global_shortcut_events(&self, hotkey_id: u32) -> Vec<String> {
        let guard = cogx_core::lock_recover(&self.global_shortcuts);
        guard
            .iter()
            .find(|(id, _)| *id == hotkey_id)
            .map(|(_, events)| events.clone())
            .unwrap_or_default()
    }

    /// 取出并移除指定标签的待补建 Solo 请求。
    pub(crate) fn take_pending_solo_open(
        &self,
        label: &str,
    ) -> Option<(u16, solo::SoloOpenRequest)> {
        let mut guard = cogx_core::lock_recover(&self.pending_solo_opens);
        guard.remove(label)
    }
}

/// 在后台提交一条 Core 操作；失败写系统日志，不阻塞窗口主线程。
pub(crate) fn spawn_core_task<F>(app: &AppHandle, event: &'static str, job: F)
where
    F: FnOnce(&mut cogx_core::runtime::state::CoreRuntime) + Send + 'static,
{
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let server = Arc::clone(&context.server);
    let core = context.server.core.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = core.call(move |core| job(core)).await {
            crate::state::log_core_call_failure(&server, event, &error);
        }
    });
}
