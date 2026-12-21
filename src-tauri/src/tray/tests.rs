// 托盘模块单元测试：菜单标识解析、模型指纹与左键唤醒优先级。

use super::menu::select_wake_window_label;
use super::model::{TrayAction, TrayModel, TraySolo, TrayWorkspace, parse_menu_id};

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

// 覆盖：菜单项标识正确解析为托盘动作，未知与空域返回 Unknown。
#[test]
fn parses_tray_menu_ids() {
    assert_eq!(parse_menu_id("show-control"), TrayAction::ShowControl);
    assert_eq!(parse_menu_id("solos:show-all"), TrayAction::ShowAllSolos);
    assert_eq!(parse_menu_id("solos:hide-all"), TrayAction::HideAllSolos);
    assert_eq!(
        parse_menu_id("solos:clear-click"),
        TrayAction::ClearClickThrough
    );
    assert_eq!(parse_menu_id("quit"), TrayAction::Quit);
    assert_eq!(
        parse_menu_id("workspace:w-00"),
        TrayAction::OpenWorkspace("w-00".to_string())
    );
    assert_eq!(
        parse_menu_id("solo:pet.local.w-00:show"),
        TrayAction::SoloShow("pet.local.w-00".to_string())
    );
    assert_eq!(
        parse_menu_id("solo:pet.local.w-00:hide"),
        TrayAction::SoloHide("pet.local.w-00".to_string())
    );
    assert_eq!(
        parse_menu_id("solo:pet.local.w-00:toggle-top"),
        TrayAction::SoloTopToggle("pet.local.w-00".to_string())
    );
    assert_eq!(
        parse_menu_id("solo:pet.local.w-00:toggle-click"),
        TrayAction::SoloClickToggle("pet.local.w-00".to_string())
    );
    assert_eq!(
        parse_menu_id("solo:pet.local.w-00:close"),
        TrayAction::SoloClose("pet.local.w-00".to_string())
    );
    assert_eq!(parse_menu_id("workspace:"), TrayAction::Unknown);
    assert_eq!(parse_menu_id("solo::show"), TrayAction::Unknown);
    assert_eq!(parse_menu_id("solo:dom:unknown"), TrayAction::Unknown);
    assert_eq!(parse_menu_id("noop"), TrayAction::Unknown);
}

// 覆盖：模型指纹对工作区/挂件状态变化敏感，相同状态输出稳定。
#[test]
fn fingerprints_tray_model_changes() {
    let base = TrayModel {
        workspaces: vec![TrayWorkspace {
            workspace_id: "w-00".to_string(),
            name: "工作区".to_string(),
            open: true,
        }],
        solos: vec![TraySolo {
            domain: "pet.local.w-00".to_string(),
            title: "桌宠".to_string(),
            always_on_top: false,
            click_through: false,
            visible: true,
        }],
    };
    assert_eq!(base.fingerprint(), base.clone().fingerprint());

    let mut changed = base.clone();
    changed.solos[0].click_through = true;
    assert_ne!(base.fingerprint(), changed.fingerprint());

    let mut hidden = base.clone();
    hidden.solos[0].visible = false;
    assert_ne!(base.fingerprint(), hidden.fingerprint());
}
