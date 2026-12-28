// 全局日志读取、导出、清理与启动阶段提取的单元测试。

use super::LogCleanupFilter;
use super::LogFilter;
use super::LogKind;
use super::cleanup_logs;
use super::export_entries;
use super::latest_startup_phases;
use super::read_entries;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use crate::test_support::create_temp_root;
use cogx_fs as fs;
use std::time::SystemTime;

// 写入一条指定目录与日期文件的 JSONL 记录。
fn append_line(
    root: &std::path::Path,
    dir: &str,
    date: &str,
    record: serde_json::Value,
) -> anyhow::Result<()> {
    let directory = if dir.is_empty() {
        root.to_path_buf()
    } else {
        root.join(dir)
    };
    fs::create_dir_all(&directory)?;
    let path = directory.join(format!("{date}.jsonl"));
    let mut existing = fs::read_to_string(&path).unwrap_or_default();
    existing.push_str(&serde_json::to_string(&record)?);
    existing.push('\n');
    fs::write(path, existing)?;
    Ok(())
}

// 覆盖：多类型日志按时间倒序、筛选级别/工作区/插件并支持分页。
#[test]
fn reads_entries_with_filters_order_and_paging() -> anyhow::Result<()> {
    let root = create_temp_root("logs-read")?;
    append_line(
        &root,
        "",
        "2026-12-18",
        serde_json::json!({
            "time": "2026-12-18T10:00:00.000Z",
            "level": "info",
            "type": "system",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "event": "events.emit",
            "result": "OK"
        }),
    )?;
    append_line(
        &root,
        "",
        "2026-12-19",
        serde_json::json!({
            "time": "2026-12-19T10:00:00.000Z",
            "level": "error",
            "type": "system",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "event": "workspace.read",
            "result": "PERMISSION_DENIED",
            "message": "denied"
        }),
    )?;
    append_line(
        &root,
        "startup",
        "2026-12-19",
        serde_json::json!({
            "time": "2026-12-19T11:00:00.000Z",
            "level": "info",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "phase": "page_ready",
            "elapsed_ms": 42
        }),
    )?;
    append_line(
        &root,
        "usage",
        "2026-12-19",
        serde_json::json!({
            "time": "2026-12-19T12:00:00.000Z",
            "level": "info",
            "type": "usage",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "data_bytes": 10
        }),
    )?;

    let all = read_entries(&root, &LogFilter::default(), 1, 10)?;
    assert_eq!(all.entries.len(), 4);
    assert_eq!(all.total, 4);
    assert_eq!(all.page, 1);
    assert_eq!(all.page_size, 10);
    assert!(!all.has_more);
    // 最新日期优先，同日按文件路径排序；检查最新一条来自 usage 或 startup
    assert!(all.entries[0].log_type == "usage" || all.entries[0].log_type == "startup");

    let page = read_entries(&root, &LogFilter::default(), 1, 2)?;
    assert_eq!(page.entries.len(), 2);
    assert_eq!(page.total, 4);
    assert!(page.has_more);
    let next = read_entries(&root, &LogFilter::default(), 2, 2)?;
    assert_eq!(next.entries.len(), 2);
    assert_eq!(next.page, 2);
    assert!(!next.has_more);

    let errors = LogFilter {
        log_type: None,
        levels: vec!["ERROR".to_string()],
        workspace_id: Some("w-00".to_string()),
        plugin_id: Some("local.alpha".to_string()),
        ..LogFilter::default()
    };
    let filtered = read_entries(&root, &errors, 1, 10)?;
    assert_eq!(filtered.entries.len(), 1);
    assert_eq!(filtered.entries[0].event.as_deref(), Some("workspace.read"));
    assert_eq!(
        filtered.entries[0].result.as_deref(),
        Some("PERMISSION_DENIED")
    );

    let startup_only = LogFilter {
        log_type: Some(LogKind::Startup),
        levels: Vec::new(),
        workspace_id: None,
        plugin_id: None,
        ..LogFilter::default()
    };
    let startup_entries = read_entries(&root, &startup_only, 1, 10)?;
    assert_eq!(startup_entries.entries.len(), 1);
    assert_eq!(startup_entries.entries[0].elapsed_ms, Some(42));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：导出只写筛选结果，export 目录不反过来进入查询与清理范围。
#[test]
fn exports_filtered_records_and_ignores_export_dir() -> anyhow::Result<()> {
    let root = create_temp_root("logs-export")?;
    append_line(
        &root,
        "",
        "2026-12-19",
        serde_json::json!({
            "time": "2026-12-19T10:00:00.000Z",
            "level": "info",
            "type": "system",
            "event": "events.emit",
            "result": "OK"
        }),
    )?;
    append_line(
        &root,
        "",
        "2026-12-19",
        serde_json::json!({
            "time": "2026-12-19T10:00:01.000Z",
            "level": "error",
            "type": "system",
            "event": "workspace.read",
            "result": "PERMISSION_DENIED"
        }),
    )?;
    let filter = LogFilter {
        log_type: Some(LogKind::System),
        levels: vec!["error".to_string()],
        workspace_id: None,
        plugin_id: None,
        ..LogFilter::default()
    };
    let exported = export_entries(&root, &filter, SystemTime::now())?;
    assert_eq!(exported.count, 1);
    assert!(exported.bytes > 0);
    let text = fs::read_to_string(&exported.path)?;
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1);
    let record: serde_json::Value = serde_json::from_str(lines[0])?;
    assert_eq!(record["event"], "workspace.read");

    let again = read_entries(&root, &LogFilter::default(), 1, 10)?;
    assert_eq!(again.entries.len(), 2);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：按日期范围与类型清理日志，缺范围或非法日期被拒。
#[test]
fn cleans_logs_by_date_range_and_type() -> anyhow::Result<()> {
    let root = create_temp_root("logs-clean")?;
    for date in ["2026-12-17", "2026-12-18", "2026-12-19"] {
        append_line(
            &root,
            "",
            date,
            serde_json::json!({ "time": date, "level": "info", "type": "system", "event": "x" }),
        )?;
        append_line(
            &root,
            "startup",
            date,
            serde_json::json!({ "time": date, "level": "info", "type": "startup", "phase": "page_ready" }),
        )?;
    }

    let missing_range = LogCleanupFilter::default();
    assert!(cleanup_logs(&root, &missing_range).is_err());
    let bad_date = LogCleanupFilter {
        log_type: None,
        before_date: Some("2026-13-01".to_string()),
        from_date: None,
        to_date: None,
    };
    assert!(cleanup_logs(&root, &bad_date).is_err());
    let reversed_range = LogCleanupFilter {
        log_type: None,
        before_date: None,
        from_date: Some("2026-12-19".to_string()),
        to_date: Some("2026-12-18".to_string()),
    };
    assert!(cleanup_logs(&root, &reversed_range).is_err());

    let filter = LogCleanupFilter {
        log_type: Some(LogKind::System),
        before_date: Some("2026-12-19".to_string()),
        from_date: None,
        to_date: None,
    };
    let result = cleanup_logs(&root, &filter)?;
    assert_eq!(result.deleted_files, 2);
    assert!(result.freed_bytes > 0);
    assert!(!root.join("2026-12-17.jsonl").exists());
    assert!(!root.join("2026-12-18.jsonl").exists());
    assert!(root.join("2026-12-19.jsonl").exists());
    // startup 日志不受系统日志清理影响
    assert!(root.join("startup").join("2026-12-17.jsonl").exists());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：读取与导出日志时对 message 中的绝对路径脱敏，保留文件名便于定位。
#[test]
fn sanitizes_absolute_paths_on_read_and_export() -> anyhow::Result<()> {
    let root = create_temp_root("logs-sanitize")?;
    append_line(
        &root,
        "",
        "2026-12-19",
        serde_json::json!({
            "time": "2026-12-19T10:00:00.000Z",
            "level": "error",
            "type": "system",
            "event": "workspace.read",
            "result": "IO_ERROR",
            "message": r"open /Users/alice/ws/notes/a.txt failed; retry C:\Users\bob\AppData\Local\cogx\logs\b.jsonl"
        }),
    )?;

    let entries = read_entries(&root, &LogFilter::default(), 1, 10)?;
    assert_eq!(entries.entries.len(), 1);
    let message = entries.entries[0].message.clone().unwrap_or_default();
    assert_eq!(message, "open <path>/a.txt failed; retry <path>/b.jsonl");
    assert!(!message.contains("alice"));
    assert!(!message.contains("bob"));
    assert_eq!(
        entries.entries[0].raw["message"],
        serde_json::Value::String(message)
    );

    let exported = export_entries(&root, &LogFilter::default(), SystemTime::now())?;
    let text = fs::read_to_string(&exported.path)?;
    assert!(!text.contains("alice"));
    assert!(!text.contains("bob"));
    assert!(text.contains("<path>/a.txt"));
    assert!(text.contains("<path>/b.jsonl"));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：启动阶段按工作区与插件筛选；旧日志缺少 started_at 时按阶段取最新一条并保持阶段顺序。
#[test]
fn extracts_latest_startup_phases_per_plugin() -> anyhow::Result<()> {
    let root = create_temp_root("logs-startup-phases")?;
    append_line(
        &root,
        "startup",
        "2026-12-18",
        serde_json::json!({
            "time": "2026-12-18T10:00:00.000Z",
            "level": "info",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "phase": "plugin_api_ready",
            "elapsed_ms": 100
        }),
    )?;
    append_line(
        &root,
        "startup",
        "2026-12-19",
        serde_json::json!({
            "time": "2026-12-19T10:00:00.000Z",
            "level": "info",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "phase": "plugin_api_ready",
            "elapsed_ms": 20
        }),
    )?;
    append_line(
        &root,
        "startup",
        "2026-12-19",
        serde_json::json!({
            "time": "2026-12-19T10:00:01.000Z",
            "level": "warn",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "phase": "page_ready",
            "elapsed_ms": 80,
            "message": "slow"
        }),
    )?;
    append_line(
        &root,
        "startup",
        "2026-12-19",
        serde_json::json!({
            "time": "2026-12-19T10:00:02.000Z",
            "level": "info",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.beta",
            "phase": "plugin_api_ready",
            "elapsed_ms": 5
        }),
    )?;

    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.alpha")?;
    let phases = latest_startup_phases(&root, &workspace_id, &plugin_id)?;
    assert_eq!(phases.len(), 2);
    assert_eq!(phases[0].phase, "plugin_api_ready");
    assert_eq!(phases[0].elapsed_ms, 20);
    assert_eq!(phases[1].phase, "page_ready");
    assert_eq!(phases[1].elapsed_ms, 80);
    assert_eq!(phases[1].message.as_deref(), Some("slow"));

    let other = PluginId::parse("local.gamma")?;
    assert!(latest_startup_phases(&root, &workspace_id, &other)?.is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：启动阶段按 started_at 只聚合同一次启动，旧批次的阶段不混入最近一次启动。
#[test]
fn extracts_only_latest_startup_batch_phases() -> anyhow::Result<()> {
    let root = create_temp_root("logs-startup-batch")?;
    // 旧一次启动：三个阶段齐全。
    append_line(
        &root,
        "startup",
        "2026-12-18",
        serde_json::json!({
            "time": "2026-12-18T10:00:00.000Z",
            "level": "info",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "phase": "token_ready",
            "elapsed_ms": 0,
            "started_at": 1000
        }),
    )?;
    append_line(
        &root,
        "startup",
        "2026-12-18",
        serde_json::json!({
            "time": "2026-12-18T10:00:01.000Z",
            "level": "info",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "phase": "plugin_api_ready",
            "elapsed_ms": 100,
            "started_at": 1000
        }),
    )?;
    append_line(
        &root,
        "startup",
        "2026-12-18",
        serde_json::json!({
            "time": "2026-12-18T10:00:02.000Z",
            "level": "info",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "phase": "page_ready",
            "elapsed_ms": 200,
            "started_at": 1000
        }),
    )?;
    // 新一次启动：只完成到 plugin_api_ready。
    append_line(
        &root,
        "startup",
        "2026-12-19",
        serde_json::json!({
            "time": "2026-12-19T10:00:00.000Z",
            "level": "info",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "phase": "token_ready",
            "elapsed_ms": 0,
            "started_at": 2000
        }),
    )?;
    append_line(
        &root,
        "startup",
        "2026-12-19",
        serde_json::json!({
            "time": "2026-12-19T10:00:01.000Z",
            "level": "info",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "phase": "plugin_api_ready",
            "elapsed_ms": 30,
            "started_at": 2000
        }),
    )?;

    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.alpha")?;
    let phases = latest_startup_phases(&root, &workspace_id, &plugin_id)?;
    assert_eq!(phases.len(), 2);
    assert_eq!(phases[0].phase, "token_ready");
    assert_eq!(phases[0].elapsed_ms, 0);
    assert_eq!(phases[1].phase, "plugin_api_ready");
    assert_eq!(phases[1].elapsed_ms, 30);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
