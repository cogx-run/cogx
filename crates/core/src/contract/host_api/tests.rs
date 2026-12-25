// Host API 参数与响应契约单元测试。

use super::DataCleanupResult;
use super::DialogPickDirectoryParams;
use super::LogListParams;
use super::OkResult;
use super::PermissionListDirsParams;
use super::PluginUpdateParams;
use super::PluginWindowUpdateParams;
use super::SettingsSetParams;
use super::ThemeListParams;
use super::WorkspaceCreateParams;

// 覆盖：plugin.runtime.window.set 能区分 background_color 缺省、null 清空与字符串设置。
#[test]
fn window_update_distinguishes_missing_and_null_background() -> anyhow::Result<()> {
    let missing: PluginWindowUpdateParams = serde_json::from_value(serde_json::json!({
        "workspace_id": "w-00",
        "plugin_id": "local.demo"
    }))?;
    assert!(missing.background_color.is_none());
    let cleared: PluginWindowUpdateParams = serde_json::from_value(serde_json::json!({
        "workspace_id": "w-00",
        "plugin_id": "local.demo",
        "background_color": null
    }))?;
    assert_eq!(cleared.background_color, Some(None));
    let colored: PluginWindowUpdateParams = serde_json::from_value(serde_json::json!({
        "workspace_id": "w-00",
        "plugin_id": "local.demo",
        "background_color": "#112233"
    }))?;
    assert_eq!(colored.background_color, Some(Some("#112233".to_string())));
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
    assert!(log.log_type.is_none());
    assert!(log.levels.is_empty());

    let theme: ThemeListParams = serde_json::from_value(serde_json::json!({}))?;
    assert!(theme.workspace_id.is_none());

    let pick: DialogPickDirectoryParams = serde_json::from_value(serde_json::json!({}))?;
    assert!(pick.title.is_none());

    let dirs: PermissionListDirsParams =
        serde_json::from_value(serde_json::json!({ "workspace_id": "w-00" }))?;
    assert!(dirs.path.is_empty());

    let settings: SettingsSetParams = serde_json::from_value(serde_json::json!({}))?;
    assert!(settings.network_proxy.is_none());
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
