// Host API 参数类型单元测试。

use super::PluginWindowUpdateParams;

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
