// Host API 描述表单元测试。

use super::HOST_METHODS;
use super::HostScopeKind;
use super::PluginWindowUpdateParams;
use super::host_method_spec;

// 覆盖：方法表名称唯一，新增方法不会与已有名称冲突。
#[test]
fn method_names_are_unique() {
    let mut names = HOST_METHODS
        .iter()
        .map(|spec| spec.name)
        .collect::<Vec<_>>();
    let total = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), total);
}

// 覆盖：作用域与主体校验规则能从描述表查到。
#[test]
fn method_specs_carry_scope_and_subject_rules() -> anyhow::Result<()> {
    let notify = host_method_spec("dialog.notify_ack")
        .ok_or_else(|| anyhow::anyhow!("missing dialog.notify_ack spec"))?;
    assert_eq!(notify.scope, HostScopeKind::DialogNotify);
    let open_devtools = host_method_spec("ui.open_devtools")
        .ok_or_else(|| anyhow::anyhow!("missing ui.open_devtools spec"))?;
    assert_eq!(open_devtools.scope, HostScopeKind::AnyHost);
    assert!(host_method_spec("not.exist").is_none());
    Ok(())
}

// 覆盖：plugin.runtime.window.update 能区分 background_color 缺省、null 清空与字符串设置。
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
