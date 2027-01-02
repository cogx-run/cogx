// 宿主事件契约单元测试：事件表、枚举、调用面、审计清单与生成物覆盖校验。

use super::EVENT_NAMES_FROM_ENUM;
use super::HOST_AUDIT_EVENTS;
use super::HOST_EVENTS;
use super::HostEventSurface;
use super::HostRequest;
use super::host_event;
use super::host_event_audited;
use super::is_host_event;

// 覆盖：审计事件清单中的每个名字都必须是真实存在的宿主事件，且不允许重复。
#[test]
fn audit_event_list_matches_registry() {
    let mut names: Vec<&str> = HOST_AUDIT_EVENTS.to_vec();
    let total = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), total, "duplicate audit event names");
    for name in HOST_AUDIT_EVENTS {
        assert!(
            host_event(name).is_some(),
            "{name} missing from HOST_EVENTS"
        );
        assert!(host_event_audited(name));
    }
    assert!(!host_event_audited("workspace.list"));
    assert!(!host_event_audited("window.minimize"));
}

// 覆盖：事件表与枚举变体集合一致、事件名唯一、摘要与类型名非空、调用面分类正确、典型请求可解码。
#[test]
fn event_table_and_requests_are_consistent() -> anyhow::Result<()> {
    let mut names: Vec<&str> = HOST_EVENTS.iter().map(|item| item.name).collect();
    let total = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), total, "duplicate host event names");
    let mut enum_names: Vec<&str> = EVENT_NAMES_FROM_ENUM.to_vec();
    enum_names.sort_unstable();
    assert_eq!(names, enum_names, "event table and enum variants diverged");
    for spec in HOST_EVENTS {
        assert!(!spec.summary.is_empty(), "{} missing summary", spec.name);
        assert!(
            !spec.data_type.is_empty(),
            "{} missing data_type",
            spec.name
        );
        assert!(
            !spec.result_type.is_empty(),
            "{} missing result_type",
            spec.name
        );
    }
    assert_eq!(
        host_event("window.minimize").map(|item| item.surface),
        Some(HostEventSurface::Ui)
    );
    assert_eq!(
        host_event("workspace.create").map(|item| item.surface),
        Some(HostEventSurface::Business)
    );
    assert!(!is_host_event("workspace.detail"));
    assert!(!is_host_event("not.exist"));

    let create: HostRequest = serde_json::from_value(serde_json::json!({
        "event": "workspace.create",
        "data": { "path": "/tmp/demo" }
    }))?;
    assert_eq!(create.event_name(), "workspace.create");

    let minimize: HostRequest = serde_json::from_value(serde_json::json!({
        "event": "window.minimize",
        "data": {}
    }))?;
    assert_eq!(minimize.event_name(), "window.minimize");

    // 入参缺必填字段：解码失败（由分发层映射为 INVALID_ARGUMENT）。
    let bad = serde_json::from_value::<HostRequest>(serde_json::json!({
        "event": "workspace.create",
        "data": {}
    }));
    assert!(bad.is_err());
    // 未知事件：解码失败（由分发层映射为 NOT_SUPPORTED）。
    let unknown = serde_json::from_value::<HostRequest>(serde_json::json!({
        "event": "workspace.detail",
        "data": {}
    }));
    assert!(unknown.is_err());
    Ok(())
}

// 覆盖：调用面归属按“是否改变运行/持久状态或结束实例”划死，防止无意改动。
#[test]
fn event_surfaces_classification_is_pinned() {
    let cases = [
        // 会结束插件或预设实例、改变持久状态：归 business，CLI / DeepLink / AI 可直接调用。
        ("tab.close", HostEventSurface::Business),
        ("tab.close_all", HostEventSurface::Business),
        ("workspace.create", HostEventSurface::Business),
        ("workspace.update", HostEventSurface::Business),
        ("plugin.run", HostEventSurface::Business),
        ("preset.run", HostEventSurface::Business),
        ("ui.select", HostEventSurface::Business),
        // 宿主窗口专属动作：标签栏视图、弹窗、导航与窗口按钮归 ui。
        ("tab.list", HostEventSurface::Ui),
        ("tab.activate", HostEventSurface::Ui),
        ("tab.reorder", HostEventSurface::Ui),
        ("file.open", HostEventSurface::Ui),
        ("dialog.alert", HostEventSurface::Ui),
        ("window.minimize", HostEventSurface::Ui),
        ("view.open_preview", HostEventSurface::Ui),
    ];
    for (name, expected) in cases {
        let spec = host_event(name).unwrap_or_else(|| panic!("{name} missing from HOST_EVENTS"));
        assert_eq!(spec.surface, expected, "{name} surface changed");
    }
}

// 覆盖：导出事件清单与类型映射到共享类型目录；TS 侧 HostEventMap 与方法名清单由这里生成。
#[test]
fn export_bindings_host_events() -> anyhow::Result<()> {
    let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("frontend")
        .join("shared")
        .join("types");
    std::fs::create_dir_all(&directory)?;
    let mut types: Vec<&str> = Vec::new();
    for spec in HOST_EVENTS {
        if spec.data_type != "NoParams" && !types.contains(&spec.data_type) {
            types.push(spec.data_type);
        }
        if !types.contains(&spec.result_type) {
            types.push(spec.result_type);
        }
    }
    types.sort_unstable();
    let mut output = String::new();
    output.push_str("// 由 Rust 事件表自动生成，禁止手改。\n\n");
    for item in &types {
        output.push_str(&format!(
            "import type {{ {item} }} from \"@cogx/shared/types/{item}\";\n"
        ));
    }
    output.push_str("\n/// 单个宿主事件的契约：入参（无参为 void）与返回类型。\n");
    output.push_str("export interface HostEventContract<Data, Result> {\n");
    output.push_str("  data: Data;\n  result: Result;\n}\n\n");
    output.push_str("/// 宿主事件到入参/返回类型的完整映射，事件名与 Rust `HOST_EVENTS` 一致。\n");
    output.push_str("export interface HostEventMap {\n");
    for spec in HOST_EVENTS {
        let data_type = if spec.data_type == "NoParams" {
            "void"
        } else {
            spec.data_type
        };
        output.push_str(&format!(
            "  \"{}\": HostEventContract<{}, {}>;\n",
            spec.name, data_type, spec.result_type
        ));
    }
    output.push_str("}\n\n");
    output.push_str("export const HOST_EVENT_NAMES = [\n");
    for spec in HOST_EVENTS {
        output.push_str(&format!("  \"{}\",\n", spec.name));
    }
    output.push_str("] as const;\n\n");
    output.push_str("export const UI_EVENT_NAMES = [\n");
    for spec in HOST_EVENTS {
        if spec.surface == HostEventSurface::Ui {
            output.push_str(&format!("  \"{}\",\n", spec.name));
        }
    }
    output.push_str("] as const;\n\n");
    output.push_str("export const BUSINESS_EVENT_NAMES = [\n");
    for spec in HOST_EVENTS {
        if spec.surface == HostEventSurface::Business {
            output.push_str(&format!("  \"{}\",\n", spec.name));
        }
    }
    output.push_str("] as const;\n");
    std::fs::write(directory.join("host_events.ts"), output)?;
    Ok(())
}
