//! 运行中插件视图：从令牌表组装 RunningPluginView 与 Solo/Weblet 默认状态策略。

use std::path::Path;

use crate::CogxError;
use crate::TokenIdentity;
use crate::contract::InstanceState;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::RunningPluginView;
use crate::contract::SoloMeta;
use crate::contract::SoloWindowState;
use crate::contract::WorkspaceId;
use crate::window_state::load_solo_state;

use super::WorkspaceRuntime;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;

// 运行中实例的元数据：展示名称、是否 Weblet 与 Solo 默认预设。
struct RunningMeta {
    title: String,
    is_weblet: bool,
    solo: SoloMeta,
}

impl CoreRuntime {
    // 查找运行中实例的令牌条目；未运行时返回 NOT_FOUND。
    pub(super) fn running_identity(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<TokenIdentity> {
        let found = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_plugin(workspace_id, plugin_id)
                .map(|(_, entry)| entry)
        };
        match found {
            Some(entry) => Ok(entry),
            None => Err(CogxError::not_found("plugin is not running").into()),
        }
    }

    // 拼装运行中实例视图：元数据取自运行期资源缓存或扫描结果，Solo 窗口状态优先取实时值。
    pub(super) fn build_running_view(
        &self,
        runtime: &WorkspaceRuntime,
        entry: &TokenIdentity,
    ) -> anyhow::Result<RunningPluginView> {
        let plugin_id = entry
            .plugin_id()
            .ok_or_else(|| CogxError::internal("plugin instance is missing plugin id"))?;
        let domain = entry
            .domain()
            .ok_or_else(|| CogxError::internal("plugin instance is missing domain"))?;
        let meta = self.running_plugin_meta(runtime, &domain, &plugin_id)?;
        let mode = entry.plugin_mode().unwrap_or(PluginMode::Dock);
        let state = entry.state().unwrap_or(InstanceState::Loading);
        let mut solo_window: Option<SoloWindowState> = None;
        let mut devtools_open = false;
        if mode == PluginMode::Solo {
            let loaded =
                effective_solo_state(&runtime.root, &plugin_id, &meta.solo, meta.is_weblet);
            solo_window = Some(loaded);
            devtools_open = self
                .solo_window(&domain)
                .map(|item| item.devtools_open)
                .unwrap_or(false);
        }
        Ok(RunningPluginView {
            plugin_id,
            title: meta.title,
            mode,
            is_weblet: meta.is_weblet,
            state,
            started_at: entry.started_at(),
            launch_id: entry.launch_id().unwrap_or(0),
            preset_id: entry.preset_id().cloned(),
            solo_window,
            transparent_allowed: !meta.is_weblet,
            devtools_open,
            memory_bytes: self.plugin_memory_bytes(&domain),
            token_ready: true,
            api_ready: state == InstanceState::Ready,
            page_ready: entry.page_ready_recorded(),
        })
    }

    // 读取插件元数据：优先运行期资源缓存，其次磁盘扫描结果，最后按插件名兜底。
    fn running_plugin_meta(
        &self,
        runtime: &WorkspaceRuntime,
        domain: &str,
        plugin_id: &PluginId,
    ) -> anyhow::Result<RunningMeta> {
        let asset_meta = {
            let assets = self.plugin_resources.assets();
            assets.get(domain).map(|asset| asset.meta.clone())
        };
        if let Some(meta) = asset_meta {
            return Ok(RunningMeta {
                title: meta.title,
                is_weblet: meta.weblet.is_some(),
                solo: meta.solo,
            });
        }
        if let Some(scanned) = runtime.scanned_plugin(plugin_id) {
            return Ok(RunningMeta {
                title: scanned.meta.title.clone(),
                is_weblet: scanned.meta.weblet.is_some(),
                solo: scanned.meta.solo.clone(),
            });
        }
        let plugin_name = plugin_id.plugin_name()?;
        Ok(RunningMeta {
            title: plugin_name.as_str().to_string(),
            is_weblet: false,
            solo: SoloMeta::default(),
        })
    }
}

// 读取并归一化 Solo 窗口生效状态：加载落盘状态或回退 meta 预设，并统一执行 Weblet 策略。
pub(super) fn effective_solo_state(
    root: &Path,
    plugin_id: &PluginId,
    solo_meta: &SoloMeta,
    is_weblet: bool,
) -> SoloWindowState {
    let mut state = load_solo_state(root, plugin_id)
        .unwrap_or_else(|| SoloWindowState::initial(solo_meta, &[]));
    state.sanitize();
    apply_solo_policy(&mut state, is_weblet);
    state
}

// 统一 Solo 外观策略：一般 Solo 插件可透明；Weblet 强制不透明、系统标题栏且不穿透。
pub(super) fn apply_solo_policy(state: &mut SoloWindowState, is_weblet: bool) {
    if is_weblet {
        state.click_through = false;
        state.titlebar = true;
        state.transparent = false;
    }
}

// 形态切换日志里的目标形态文本。
pub(super) fn mode_label(mode: PluginMode) -> &'static str {
    match mode {
        PluginMode::Dock => "DOCK",
        PluginMode::Solo => "SOLO",
        PluginMode::Wallpaper => "WALLPAPER",
    }
}
