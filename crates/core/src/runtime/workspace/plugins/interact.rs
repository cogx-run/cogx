//! 插件间交互：`cogx.plugin.run` 唤醒同工作区插件与 `cogx.plugin.exit` 结束自身实例。
//!
//! 业务校验与生命周期操作全部收口在 Core；Web 服务分发层只解析入参并调用这里的方法。

use crate::CogxError;
use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::WorkspaceId;
use crate::runtime::state::CoreRuntime;
use crate::runtime::workspace::WakeOptions;

impl CoreRuntime {
    /// 插件主动唤醒同工作区另一个插件：要求目标已安装、已收藏且启用。
    ///
    /// 目标不带点时按发送方来源解析为同源插件；已运行时聚焦当前位置，
    /// Dock 目标在启动前要求工作区主窗已打开。
    pub fn run_plugin_from_plugin(
        &self,
        workspace_id: &WorkspaceId,
        sender_plugin_id: &PluginId,
        raw_target: &str,
    ) -> anyhow::Result<()> {
        let target_text = raw_target.trim();
        if target_text.is_empty() || target_text.contains('*') {
            return Err(CogxError::invalid_argument(
                "plugin.run target must be an exact plugin id",
            )
            .into());
        }
        let target_id = resolve_run_target(sender_plugin_id, target_text)?;
        let runtime = self.workspace_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = match runtime.scanned_plugin(&target_id) {
            Some(value) => value,
            None => {
                return Err(
                    CogxError::not_found("plugin is not installed in this workspace").into(),
                );
            }
        };
        let entry = runtime.entry(&target_id);
        let source = target_id.source()?;
        let is_built_in = source.is_built_in();
        let (favorited, enabled) = match &entry {
            Some(item) => (item.favorited, item.enabled),
            None => (is_built_in, is_built_in),
        };
        if !is_built_in && !favorited {
            return Err(
                CogxError::new(ErrorCode::NotFound, "plugin is not in this workspace").into(),
            );
        }
        if !enabled {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "plugin is disabled; enable it in Control Center first",
            )
            .into());
        }
        let already_running =
            self.with_tokens(|tokens| tokens.find_plugin(workspace_id, &target_id).is_some());
        if !already_running {
            let is_weblet = scanned.meta.weblet.is_some();
            let mode = if is_weblet {
                PluginMode::Solo
            } else {
                entry
                    .as_ref()
                    .and_then(|item| item.default_mode)
                    .unwrap_or(scanned.meta.default_mode)
            };
            if mode == PluginMode::Dock {
                let label = crate::address::workspace_label(workspace_id);
                let main_open = self.with_tokens(|tokens| tokens.lookup_by_label(&label).is_some());
                if !main_open {
                    return Err(CogxError::new(
                        ErrorCode::NotSupported,
                        "workspace main window is not open",
                    )
                    .into());
                }
            }
        }
        let options = WakeOptions {
            focus_when_running: true,
            notify_failure: false,
            ..WakeOptions::default()
        };
        self.open_plugin_internal(workspace_id, &target_id, options)?;
        Ok(())
    }

    /// 插件主动结束自身实例：结束运行态、吊销令牌、记日志并通知插件列表刷新。
    pub fn exit_plugin_from_self(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        domain: &str,
    ) -> anyhow::Result<()> {
        let token_text = self.with_tokens(|tokens| {
            tokens
                .find_by_domain(domain)
                .map(|(token, _)| token.as_str().to_string())
        });
        // 仅壁纸镜像运行时的 plugin.exit：按镜像域结束自身并关闭壁纸窗口、同步运行标记。
        let wallpaper = self.with_tokens(|tokens| {
            tokens
                .lookup_by_domain(domain)
                .map(|entry| entry.is_wallpaper())
                .unwrap_or(false)
        });
        if wallpaper {
            let removed = self.terminate_instance(domain, None, false, |_| {});
            let Some(removed) = removed else {
                return Err(CogxError::not_found("plugin instance has ended").into());
            };
            if let Some(token) = token_text {
                self.mark_token_ended(&token);
            }
            let display_id = removed.wallpaper_display_id().map(str::to_string);
            let window_label = removed.window_label().unwrap_or_default().to_string();
            if let Some(display_id) = display_id {
                self.set_workspace_wallpaper_running(workspace_id, &display_id, false);
            }
            self.request_window(
                crate::runtime::window_request::WindowRequest::CloseWallpaper {
                    domain: domain.to_string(),
                    window_label,
                },
            );
            self.logger.log_system(
                "info",
                Some(workspace_id),
                Some(plugin_id),
                "wallpaper.lifecycle",
                "EXITED",
                None,
            );
            self.broadcast_host_event(
                crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
                serde_json::json!({ "workspace_id": workspace_id.as_str() }),
            );
            return Ok(());
        }
        let terminated = self.terminate_plugin_instance(workspace_id, plugin_id);
        if terminated.is_none() {
            return Err(CogxError::not_found("plugin instance has ended").into());
        }
        if let Some(token) = token_text {
            self.mark_token_ended(&token);
        }
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.exit",
            "EXITED",
            None,
        );
        self.notify_plugins_changed(workspace_id);
        Ok(())
    }
}

// 目标不带点时按发送方来源解析为同源插件；带点时按完整插件标识解析。
fn resolve_run_target(sender: &PluginId, raw: &str) -> anyhow::Result<PluginId> {
    if raw.contains('.') {
        return PluginId::parse(raw);
    }
    let source = sender.source()?;
    let plugin_name = PluginName::parse(raw)?;
    Ok(PluginId::from_parts(&source, &plugin_name))
}
