// 插件方法分发表：方法名与处理器一一登记，分发与注册表比对都基于同一份名单。

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;

use super::DispatchOutput;
use super::PluginCall;
use super::auth::handle_request_auth;
use super::events::handle_events_emit;
use super::events::handle_events_off;
use super::events::handle_events_on;
use super::fetch::handle_fetch;
use super::files::FileNamespace;
use super::files::handle_file_delete;
use super::files::handle_file_list;
use super::files::handle_file_read;
use super::files::handle_file_write;
use super::internal::handle_open_devtools;
use super::internal::handle_open_plugin_settings;
use super::internal::handle_page_ready;
use super::internal::handle_page_state;
use super::internal::handle_ready;
use super::internal::handle_start_dragging;
use super::notify::handle_confirm;
use super::notify::handle_notify;
use super::open_url::handle_open_url;
use super::plugin::handle_plugin_exit;
use super::plugin::handle_plugin_run;
use super::storage::handle_storage_usage;
use super::timer::handle_timer_after;
use super::timer::handle_timer_at;
use super::timer::handle_timer_clear;
use super::timer::handle_timer_every;
use super::weblet::handle_weblet_local_fetch;
use super::window::handle_window_close;
use super::window::handle_window_minimize;
use super::window::handle_window_state;
use super::window::handle_window_toggle_fullscreen;
use super::window::handle_window_toggle_maximize;

// 插件方法分发表：每个方法在这里登记一次名称与处理器，分发与注册表比对都基于同一份名单。
macro_rules! plugin_methods {
    (($state:ident, $connection:ident, $workspace:ident, $plugin:ident, $domain:ident, $auth:ident, $method:ident, $params:ident, $payload:ident) => { $( $name:literal => $handler:expr ),* $(,)? }) => {
        /// 分发层实际登记的方法名，供一致性测试与注册表比对。
        #[cfg(test)]
        pub(super) const DISPATCHED_PLUGIN_METHODS: &[&str] = &[ $( $name ),* ];

        pub(super) async fn dispatch_plugin_method(call: PluginCall, payload_bytes: &[u8]) -> anyhow::Result<DispatchOutput> {
            let PluginCall {
                state: $state,
                connection_id: $connection,
                workspace_id: $workspace,
                plugin_id: $plugin,
                domain: $domain,
                auth: $auth,
                method: $method,
                params: $params,
            } = call;
            let $state = &$state;
            let $auth = &$auth;
            let $method = $method.as_str();
            let $payload = payload_bytes;
            match $method {
                $( $name => $handler, )*
                other => Err(CogxError::new(
                    ErrorCode::NotSupported,
                    format!("method not supported: {other}"),
                )
                .into()),
            }
        }
    };
}

plugin_methods! {
    (state, connection_id, workspace_id, plugin_id, domain, auth, method, params, payload) => {
    "internal.ready" => handle_ready(
        state,
        connection_id,
        &domain,
        &workspace_id,
        &plugin_id,
        params,
    )
    .await
    .map(DispatchOutput::json),
    "internal.page_ready" => handle_page_ready(
        state,
        &domain,
        &workspace_id,
        &plugin_id,
        params,
    )
    .await
    .map(DispatchOutput::json),
    "internal.page_state" => handle_page_state(state, connection_id, params)
        .await
        .map(DispatchOutput::json),
    "internal.start_dragging" => handle_start_dragging(state, &domain)
        .await
        .map(DispatchOutput::json),
    "internal.open_devtools" => handle_open_devtools(state, &domain)
        .await
        .map(DispatchOutput::json),
    "internal.open_plugin_settings" => {
        handle_open_plugin_settings(state, &workspace_id, &plugin_id)
            .await
            .map(DispatchOutput::json)
    },
    "internal.weblet_local_fetch" => {
        handle_weblet_local_fetch(state, &domain, params).await
    },
    "events.on" => handle_events_on(
        state,
        connection_id,
        &workspace_id,
        &plugin_id,
        params,
    )
    .await
    .map(DispatchOutput::json),
    "events.off" => handle_events_off(state, connection_id, params)
        .await
        .map(DispatchOutput::json),
    "events.emit" => handle_events_emit(
        state,
        &workspace_id,
        &plugin_id,
        params,
        payload,
    )
    .await
    .map(DispatchOutput::json),
    "storage.read" => handle_file_read(
        state,
        &workspace_id,
        &plugin_id,
        auth,
        FileNamespace::Storage,
        "storage.read",
        params,
    )
    .await,
    "storage.write" => {
        handle_file_write(
            state,
            &workspace_id,
            &plugin_id,
            auth,
            FileNamespace::Storage,
            "storage.write",
            params,
            payload,
        )
        .await
    },
    "storage.list" => handle_file_list(
        state,
        &workspace_id,
        &plugin_id,
        auth,
        FileNamespace::Storage,
        "storage.list",
        params,
    )
    .await,
    "storage.delete" => handle_file_delete(
        state,
        &workspace_id,
        &plugin_id,
        auth,
        FileNamespace::Storage,
        "storage.delete",
        params,
    )
    .await,
    "storage.usage" => handle_storage_usage(state, &workspace_id, &plugin_id, auth).await,
    "workspace.read" => handle_file_read(
        state,
        &workspace_id,
        &plugin_id,
        auth,
        FileNamespace::Workspace,
        "workspace.read",
        params,
    )
    .await,
    "workspace.write" => {
        handle_file_write(
            state,
            &workspace_id,
            &plugin_id,
            auth,
            FileNamespace::Workspace,
            "workspace.write",
            params,
            payload,
        )
        .await
    },
    "workspace.list" => handle_file_list(
        state,
        &workspace_id,
        &plugin_id,
        auth,
        FileNamespace::Workspace,
        "workspace.list",
        params,
    )
    .await,
    "workspace.delete" => handle_file_delete(
        state,
        &workspace_id,
        &plugin_id,
        auth,
        FileNamespace::Workspace,
        "workspace.delete",
        params,
    )
    .await,
    "timer.every" => handle_timer_every(
        state,
        connection_id,
        &workspace_id,
        &plugin_id,
        &domain,
        params,
    )
    .await
    .map(DispatchOutput::json),
    "timer.after" => handle_timer_after(
        state,
        connection_id,
        &workspace_id,
        &plugin_id,
        &domain,
        params,
    )
    .await
    .map(DispatchOutput::json),
    "timer.at" => handle_timer_at(
        state,
        connection_id,
        &workspace_id,
        &plugin_id,
        &domain,
        params,
    )
    .await
    .map(DispatchOutput::json),
    "timer.clear" => handle_timer_clear(state, connection_id, params)
        .await
        .map(DispatchOutput::json),
    "window.minimize" => handle_window_minimize(state, &plugin_id, &domain)
        .await
        .map(DispatchOutput::json),
    "window.toggle_maximize" => handle_window_toggle_maximize(state, &plugin_id, &domain)
        .await
        .map(DispatchOutput::json),
    "window.toggle_fullscreen" => handle_window_toggle_fullscreen(state, &plugin_id, &domain)
        .await
        .map(DispatchOutput::json),
    "window.close" => handle_window_close(state, &plugin_id, &domain)
        .await
        .map(DispatchOutput::json),
    "window.state" => handle_window_state(state, &plugin_id, &domain)
        .await
        .map(DispatchOutput::json),
    "notify" => handle_notify(state, &workspace_id, &plugin_id, params)
        .await
        .map(DispatchOutput::json),
    "confirm" => handle_confirm(state, &workspace_id, &plugin_id, params)
        .await
        .map(DispatchOutput::json),
    "open_url" => handle_open_url(state, &workspace_id, &plugin_id, params)
        .await
        .map(DispatchOutput::json),
    "request_auth" => handle_request_auth(state, &workspace_id, &plugin_id, params)
        .await
        .map(DispatchOutput::json),
    "plugin.run" => handle_plugin_run(state, &workspace_id, &plugin_id, params)
        .await
        .map(DispatchOutput::json),
    "plugin.exit" => handle_plugin_exit(state, &workspace_id, &plugin_id, &domain)
        .await
        .map(DispatchOutput::json),
    "fetch" => handle_fetch(state, &workspace_id, &plugin_id, auth, params, payload).await,
    }
}
