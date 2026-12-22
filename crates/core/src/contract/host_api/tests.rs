// Host API 描述表单元测试。

use super::HOST_METHODS;
use super::HostScopeKind;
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
fn method_specs_carry_scope_and_subject_rules() {
    let notify = host_method_spec("notify.ack").expect("notify.ack spec");
    assert_eq!(notify.scope, HostScopeKind::DialogNotify);
    let open_devtools = host_method_spec("ui.open_devtools").expect("ui.open_devtools spec");
    assert_eq!(open_devtools.scope, HostScopeKind::AnyHost);
    assert!(host_method_spec("not.exist").is_none());
}
