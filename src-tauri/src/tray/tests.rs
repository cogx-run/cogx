// 托盘模块单元测试：菜单标识解析、模型指纹、工作区溢出拆分与左键唤醒优先级。

use super::menu::select_wake_window_label;
use super::model::{
    TRAY_WORKSPACE_VISIBLE_LIMIT, TrayAction, TrayModel, TrayWorkspace, parse_menu_id,
    split_tray_workspaces,
};

// 覆盖：托盘左键优先唤起工作区主窗，其次控制中心，没有窗口时返回 None。
#[test]
fn selects_wake_window_label_by_priority() {
    let labels = vec![
        "control".to_string(),
        "workspace-w-01".to_string(),
        "workspace-w-00".to_string(),
        "dock-w-00".to_string(),
        "notify-n-1".to_string(),
    ];
    assert_eq!(
        select_wake_window_label(&labels).as_deref(),
        Some("workspace-w-00")
    );
    let control_only = vec!["control".to_string(), "dialog".to_string()];
    assert_eq!(
        select_wake_window_label(&control_only).as_deref(),
        Some("control")
    );
    let none = vec!["dialog".to_string()];
    assert_eq!(select_wake_window_label(&none), None);
}

// 覆盖：菜单项标识正确解析为托盘动作，挂件菜单标识已移除并按未知处理。
#[test]
fn parses_tray_menu_ids() {
    assert_eq!(parse_menu_id("show-control"), TrayAction::ShowControl);
    assert_eq!(parse_menu_id("quit"), TrayAction::Quit);
    assert_eq!(
        parse_menu_id("workspace:w-00"),
        TrayAction::OpenWorkspace("w-00".to_string())
    );
    assert_eq!(parse_menu_id("workspace:"), TrayAction::Unknown);
    assert_eq!(parse_menu_id("solos:show-all"), TrayAction::Unknown);
    assert_eq!(
        parse_menu_id("solo:pet.local.w-00:show"),
        TrayAction::Unknown
    );
    assert_eq!(parse_menu_id("noop"), TrayAction::Unknown);
}

// 覆盖：模型指纹对工作区名称与打开状态变化敏感，相同状态输出稳定。
#[test]
fn fingerprints_tray_model_changes() {
    let base = TrayModel {
        workspaces: vec![TrayWorkspace {
            workspace_id: "w-00".to_string(),
            name: "工作区".to_string(),
            open: true,
        }],
    };
    assert_eq!(base.fingerprint(), base.clone().fingerprint());
    let mut renamed = base.clone();
    renamed.workspaces[0].name = "新名称".to_string();
    assert_ne!(base.fingerprint(), renamed.fingerprint());
    let mut closed = base.clone();
    closed.workspaces[0].open = false;
    assert_ne!(base.fingerprint(), closed.fingerprint());
}

// 覆盖：工作区未超限时全部直接展示；超限时留出一级位置给更多，其余按顺序进入二级菜单。
#[test]
fn splits_workspaces_into_visible_and_more() {
    let make = |count: usize| -> Vec<TrayWorkspace> {
        (0..count)
            .map(|index| TrayWorkspace {
                workspace_id: format!("w-{index:02}"),
                name: format!("工作区{index}"),
                open: false,
            })
            .collect()
    };
    let small = make(TRAY_WORKSPACE_VISIBLE_LIMIT);
    let (visible, overflow) = split_tray_workspaces(&small);
    assert_eq!(visible.len(), TRAY_WORKSPACE_VISIBLE_LIMIT);
    assert!(overflow.is_empty());

    let large = make(TRAY_WORKSPACE_VISIBLE_LIMIT + 2);
    let (visible, overflow) = split_tray_workspaces(&large);
    assert_eq!(visible.len(), TRAY_WORKSPACE_VISIBLE_LIMIT - 1);
    assert_eq!(overflow.len(), 3);
    assert_eq!(visible[0].workspace_id, "w-00");
    assert_eq!(overflow[0].workspace_id, "w-07");
    assert_eq!(overflow[2].workspace_id, "w-09");
}
