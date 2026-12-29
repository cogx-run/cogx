// Host API 参数与响应契约单元测试。

use super::DataCleanupResult;
use super::DialogPickDirectoryParams;
use super::LogListParams;
use super::OkResult;
use super::PermissionPathParams;
use super::PluginUpdateParams;
use super::PluginWindowUpdateParams;
use super::SettingsUpdateParams;
use super::ThemeListParams;
use super::WorkspaceCreateParams;

// 覆盖：plugin.runtime.window.set 的 titlebar 与 transparent 支持缺省与显式设置。
#[test]
fn window_update_accepts_titlebar_and_transparent_patch() -> anyhow::Result<()> {
    let missing: PluginWindowUpdateParams = serde_json::from_value(serde_json::json!({
        "workspace_id": "w-00",
        "plugin_id": "local.demo"
    }))?;
    assert!(missing.titlebar.is_none());
    assert!(missing.transparent.is_none());
    let updated: PluginWindowUpdateParams = serde_json::from_value(serde_json::json!({
        "workspace_id": "w-00",
        "plugin_id": "local.demo",
        "titlebar": false,
        "transparent": true
    }))?;
    assert_eq!(updated.titlebar, Some(false));
    assert_eq!(updated.transparent, Some(true));
    Ok(())
}

// 覆盖：各 Host API 参数允许省略可选字段并落到默认值，与生成的 TS 可选字段一致。
#[test]
fn params_accept_minimal_objects_with_defaults() -> anyhow::Result<()> {
    let create: WorkspaceCreateParams =
        serde_json::from_value(serde_json::json!({ "path": "/tmp/demo" }))?;
    assert!(create.name.is_none());
    assert!(!create.open_on_startup);

    let plugin: PluginUpdateParams = serde_json::from_value(serde_json::json!({
        "workspace_id": "w-00",
        "plugin_id": "local.demo"
    }))?;
    assert!(plugin.enabled.is_none());
    assert!(plugin.default_mode.is_none());

    let log: LogListParams = serde_json::from_value(serde_json::json!({}))?;
    assert!(log.filter.log_type.is_none());
    assert!(log.filter.levels.is_empty());

    let theme: ThemeListParams = serde_json::from_value(serde_json::json!({}))?;
    assert!(theme.workspace_id.is_none());

    let pick: DialogPickDirectoryParams = serde_json::from_value(serde_json::json!({}))?;
    assert!(pick.title.is_none());

    let dirs: PermissionPathParams =
        serde_json::from_value(serde_json::json!({ "workspace_id": "w-00" }))?;
    assert!(dirs.path.is_empty());

    let settings: SettingsUpdateParams = serde_json::from_value(serde_json::json!({}))?;
    assert!(settings.network_proxy.is_none());
    assert!(settings.language.is_none());
    Ok(())
}

// 覆盖：响应契约结构序列化字段与前端生成的 TS 结果类型同名同义。
#[test]
fn result_contracts_serialize_expected_shapes() -> anyhow::Result<()> {
    assert_eq!(
        serde_json::to_value(OkResult { ok: true })?,
        serde_json::json!({ "ok": true })
    );
    assert_eq!(
        serde_json::to_value(DataCleanupResult {
            freed_bytes: 8,
            plugin_count: 1,
            theme_backup_count: 0,
        })?,
        serde_json::json!({
            "freed_bytes": 8,
            "plugin_count": 1,
            "theme_backup_count": 0
        })
    );
    Ok(())
}
