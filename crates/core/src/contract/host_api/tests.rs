// Host API 方法名总表单元测试。

use super::HOST_METHODS;
use super::PluginWindowUpdateParams;
use super::is_host_method;

// 覆盖：方法表名称唯一，新增方法不会与已有名称冲突。
#[test]
fn method_names_are_unique() {
    let mut names = HOST_METHODS.to_vec();
    let total = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), total);
}

// 覆盖：总表里的方法名都能被识别，未登记方法一律拒绝。
#[test]
fn known_methods_are_recognized() {
    assert!(is_host_method("dialog.notify_ack"));
    assert!(is_host_method("ui.devtools.open"));
    assert!(is_host_method("workspace.list"));
    assert!(!is_host_method("not.exist"));
}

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
