//! 保留令牌的插件重启：关闭旧展示面、从磁盘重载数据、原地更新令牌表参数后按目标位置重新展示。

use crate::contract::InstanceState;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginView;
use crate::contract::WorkspaceId;
use crate::identity::WindowKind;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::time::now_unix_ms;

use super::plugins::WakeOptions;

impl CoreRuntime {
    /// 重启插件：保留原令牌，更新令牌表参数并切换展示面；令牌不存在时按参数新建实例。
    ///
    /// 固定步骤：解析目标位置 → 重置旧运行态（保留令牌）→ 更新令牌表 → 启动看护 →
    /// 关闭旧展示面 → 打开展示面 → 广播刷新。所有入口（模式切换、故障重启、预设槽位重开、
    /// 插件 API 重启）都走这一条流程。
    pub fn restart_plugin_with_options(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        options: WakeOptions,
    ) -> anyhow::Result<PluginView> {
        let existing = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_plugin(workspace_id, plugin_id)
        };
        let Some((token, old_entry)) = existing else {
            return self.open_plugin_internal(workspace_id, plugin_id, options);
        };
        let runtime = self.workspace_runtime(workspace_id)?;
        let runnable = self.inspect_runnable_plugin(&runtime, workspace_id, plugin_id)?;
        let mode = self.resolve_plugin_mode(
            options.force_mode,
            None,
            runnable.scanned.meta.default_mode,
            old_entry.plugin_mode(),
            runnable.is_weblet,
        )?;
        let target_preset = if options.preserve_presentation {
            old_entry.preset_id().cloned()
        } else {
            options.preset_id.clone()
        };
        let wallpaper_display_id = if mode == PluginMode::Wallpaper {
            Some(Self::resolve_wallpaper_display(
                options.wallpaper_display_id.as_deref(),
                old_entry.display_id(),
            )?)
        } else {
            None
        };
        let window_label = if options.preserve_presentation
            && let Some(label) = old_entry.window_label()
        {
            label.to_string()
        } else {
            self.resolve_plugin_window_label(
                workspace_id,
                plugin_id,
                mode,
                runnable.is_weblet,
                options.window_label_override.as_deref(),
                wallpaper_display_id.as_deref(),
            )?
        };
        let domain = runnable.domain;
        let scanned = runnable.scanned;
        // 从磁盘重新加载授权、配额与占用统计，再更新令牌表参数。
        let auth = runtime.permissions.read_record(plugin_id);
        runtime.storage.initialize_usage(plugin_id)?;
        runtime
            .storage
            .set_quota(plugin_id, crate::quota_mb_to_bytes(auth.quota_mb));
        let old_mode = old_entry.plugin_mode();
        let old_label = old_entry.window_label().map(str::to_string);
        let old_solo_label = old_entry.solo_window().map(|window| window.label.clone());
        self.reset_instance_keeping_token(workspace_id, plugin_id);
        let started_at = now_unix_ms();
        let launch_id = self.next_launch_id();
        let config = crate::effective_config(&runtime.root, plugin_id, &scanned.meta.config);
        {
            let mut tokens = lock_recover(&self.tokens);
            tokens.update_entry(&token, |entry| {
                if let Some(plugin) = entry.as_plugin_mut() {
                    plugin.plugin_mode = mode;
                    plugin.window_kind = WindowKind::for_plugin_mode(mode);
                    plugin.window_label = window_label.clone();
                    plugin.preset_id = target_preset.clone();
                    plugin.state = InstanceState::Loading;
                    plugin.started_at = started_at;
                    plugin.page_connections.clear();
                    plugin.page_ready_recorded = false;
                    plugin.auth = auth;
                    plugin.config = Some(config);
                    plugin.display_id = wallpaper_display_id.clone();
                    plugin.launch_id = launch_id;
                }
            });
        }
        self.finish_instance_launch(
            workspace_id,
            plugin_id,
            &domain,
            &scanned,
            &token,
            launch_id,
            started_at,
        );
        self.dismiss_plugin_presentation(
            workspace_id,
            plugin_id,
            &domain,
            old_mode,
            old_label.as_deref(),
            old_solo_label.as_deref(),
            mode,
            &window_label,
            target_preset.as_ref(),
        );
        self.present_plugin_instance(
            workspace_id,
            plugin_id,
            &runtime,
            &scanned,
            mode,
            target_preset.as_ref(),
            &domain,
            wallpaper_display_id.as_deref(),
            launch_id,
            true,
        );
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        self.notify_presets_changed(workspace_id);
        Ok(view)
    }
}
