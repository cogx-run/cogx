// 日志写入器单元测试：覆盖时间戳格式化、JSONL 落盘、并发写入、flush 与丢弃摘要。

use super::JsonlLogger;
use super::LogFilter;
use super::flush_root;
use super::record::LogSink;
use super::write_dropped_summary;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use crate::time::format_timestamp;
use cogx_fs as fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::UNIX_EPOCH;

// 读取 startup 子目录下全部 JSONL 行，供断言记录数量与内容。
fn read_all_lines(root: &Path) -> anyhow::Result<Vec<String>> {
    let directory = root.join("startup");
    let mut lines: Vec<String> = Vec::new();
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        for line in text.lines() {
            if !line.trim().is_empty() {
                lines.push(line.to_string());
            }
        }
    }
    Ok(lines)
}

// 覆盖：Unix 纪元与当日最后一毫秒的 UTC 日期/时间格式。
#[test]
fn formats_epoch_and_end_of_day() -> anyhow::Result<()> {
    let (date, timestamp) = format_timestamp(UNIX_EPOCH);
    assert_eq!(date, "1970-01-01");
    assert_eq!(timestamp, "1970-01-01T00:00:00.000Z");

    let time = UNIX_EPOCH + Duration::from_millis(86_400_000 - 1);
    let (date, timestamp) = format_timestamp(time);
    assert_eq!(date, "1970-01-01");
    assert_eq!(timestamp, "1970-01-01T23:59:59.999Z");
    Ok(())
}

// 覆盖：闰日时间正确换算，纪元之前回退 1970-01-01。
#[test]
fn formats_leap_day_and_pre_epoch_falls_back() -> anyhow::Result<()> {
    // 2024-02-29T12:34:56.789Z
    let time = UNIX_EPOCH + Duration::from_millis(1_709_210_096_789);
    let (date, timestamp) = format_timestamp(time);
    assert_eq!(date, "2024-02-29");
    assert_eq!(timestamp, "2024-02-29T12:34:56.789Z");

    let before_epoch = match UNIX_EPOCH.checked_sub(Duration::from_secs(1)) {
        Some(value) => value,
        None => UNIX_EPOCH,
    };
    let (date, timestamp) = format_timestamp(before_epoch);
    assert_eq!(date, "1970-01-01");
    assert_eq!(timestamp, "1970-01-01T00:00:00.000Z");
    Ok(())
}

// 覆盖：启动日志由写线程写入 startup 目录，字段与可选 message 正确输出。
#[test]
fn writes_startup_jsonl_records() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("log-write")?;
    let logger = JsonlLogger::new(root.clone());
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.alpha")?;
    logger.log_startup(
        "info",
        &workspace_id,
        &plugin_id,
        "token_ready",
        0,
        None,
        1_700_000_000_000,
    );
    logger.log_startup(
        "warn",
        &workspace_id,
        &plugin_id,
        "page_ready",
        12_345,
        Some("slow page load"),
        1_700_000_000_000,
    );
    logger.flush();

    let lines = read_all_lines(&root)?;
    assert_eq!(lines.len(), 2);
    let first: serde_json::Value = serde_json::from_str(&lines[0])?;
    assert_eq!(first["type"], "startup");
    assert_eq!(first["level"], "info");
    assert_eq!(first["workspace_id"], "w-00");
    assert_eq!(first["plugin_id"], "local.alpha");
    assert_eq!(first["phase"], "token_ready");
    assert_eq!(first["elapsed_ms"], 0);
    assert_eq!(first["started_at"], 1_700_000_000_000_i64);
    assert!(first.get("message").is_none());
    assert!(first["time"].as_str().unwrap_or("").ends_with('Z'));

    let second: serde_json::Value = serde_json::from_str(&lines[1])?;
    assert_eq!(second["level"], "warn");
    assert_eq!(second["elapsed_ms"], 12_345);
    assert_eq!(second["message"], "slow page load");

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：系统日志写入根目录，支持带插件身份与全局无身份两种记录。
#[test]
fn writes_system_jsonl_records() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("log-system")?;
    let logger = JsonlLogger::new(root.clone());
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.alpha")?;
    logger.log_system(
        "error",
        Some(&workspace_id),
        Some(&plugin_id),
        "events.emit",
        "INVALID_ARGUMENT",
        Some("invalid plugin identity"),
    );
    logger.log_system("error", None, None, "server", "stopped", Some("boom"));
    logger.flush();

    let mut lines: Vec<String> = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        for line in text.lines() {
            lines.push(line.to_string());
        }
    }
    lines.sort();
    assert_eq!(lines.len(), 2);
    let mut has_plugin_record = false;
    let mut has_server_record = false;
    for line in &lines {
        let record: serde_json::Value = serde_json::from_str(line)?;
        assert_eq!(record["type"], "system");
        assert_eq!(record["level"], "error");
        if record["event"] == "events.emit" {
            assert_eq!(record["workspace_id"], "w-00");
            assert_eq!(record["plugin_id"], "local.alpha");
            assert_eq!(record["result"], "INVALID_ARGUMENT");
            assert_eq!(record["message"], "invalid plugin identity");
            has_plugin_record = true;
        }
        if record["event"] == "server" {
            assert!(record["workspace_id"].is_null());
            assert!(record["plugin_id"].is_null());
            assert_eq!(record["result"], "stopped");
            has_server_record = true;
        }
    }
    assert!(has_plugin_record);
    assert!(has_server_record);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：多线程并发投递时写线程串行落盘，每条记录都是完整 JSON 行。
#[test]
fn concurrent_writes_keep_jsonl_lines_intact() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("log-concurrent")?;
    let logger = Arc::new(JsonlLogger::new(root.clone()));
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.alpha")?;
    let mut handles = Vec::new();
    for thread_index in 0..4 {
        let thread_logger = Arc::clone(&logger);
        let thread_workspace = workspace_id.clone();
        let thread_plugin = plugin_id.clone();
        handles.push(std::thread::spawn(move || {
            for item_index in 0..10 {
                let elapsed = thread_index * 100 + item_index;
                thread_logger.log_startup(
                    "info",
                    &thread_workspace,
                    &thread_plugin,
                    "phase",
                    elapsed,
                    None,
                    i64::try_from(thread_index).unwrap_or_default(),
                );
            }
        }));
    }
    for handle in handles {
        if handle.join().is_err() {
            return Err(anyhow::anyhow!("log writer thread panicked"));
        }
    }
    logger.flush();
    let lines = read_all_lines(&root)?;
    assert_eq!(lines.len(), 40);
    for line in &lines {
        let record: serde_json::Value = serde_json::from_str(line)?;
        assert_eq!(record["type"], "startup");
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：按根目录刷出队列后无需显式 flush 即可立即读到新日志。
#[test]
fn flushes_registered_logger_by_root() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("log-flush-root")?;
    let logger = JsonlLogger::new(root.clone());
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.alpha")?;
    logger.log_startup(
        "info",
        &workspace_id,
        &plugin_id,
        "page_ready",
        8,
        None,
        1_700_000_000_000,
    );
    flush_root(&root);
    let lines = read_all_lines(&root)?;
    assert_eq!(lines.len(), 1);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：经写线程清理日志会先释放文件句柄，清理后可继续写入且被清理记录不再出现。
#[test]
fn cleanup_via_writer_releases_handles_and_keeps_writing() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("log-cleanup-writer")?;
    let logger = JsonlLogger::new(root.clone());
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.alpha")?;
    logger.log_system(
        "info",
        Some(&workspace_id),
        Some(&plugin_id),
        "keep.a",
        "OK",
        None,
    );
    logger.log_system(
        "error",
        Some(&workspace_id),
        Some(&plugin_id),
        "drop.b",
        "ERR",
        None,
    );
    let filter = LogFilter {
        levels: vec!["error".to_string()],
        ..LogFilter::default()
    };
    let result = logger.cleanup_logs(&filter)?;
    assert_eq!(result.deleted_entries, 1);
    logger.log_system(
        "info",
        Some(&workspace_id),
        Some(&plugin_id),
        "keep.c",
        "OK",
        None,
    );
    logger.flush();
    let mut lines: Vec<String> = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        for line in text.lines() {
            if !line.trim().is_empty() {
                lines.push(line.to_string());
            }
        }
    }
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().any(|line| line.contains("keep.a")));
    assert!(lines.iter().any(|line| line.contains("keep.c")));
    assert!(!lines.iter().any(|line| line.contains("drop.b")));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：句柄销毁时关闭队列并排空剩余记录。
#[test]
fn drains_pending_records_on_drop() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("log-drop-drain")?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.alpha")?;
    let logger = JsonlLogger::new(root.clone());
    logger.log_startup(
        "info",
        &workspace_id,
        &plugin_id,
        "token_ready",
        0,
        None,
        1_700_000_000_000,
    );
    drop(logger);
    let lines = read_all_lines(&root)?;
    assert_eq!(lines.len(), 1);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：系统与启动日志写入前对 message 脱敏，落盘文件不含绝对路径与用户名。
#[test]
fn sanitizes_absolute_paths_before_writing() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("log-sanitize-write")?;
    let logger = JsonlLogger::new(root.clone());
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.alpha")?;
    logger.log_system(
        "error",
        Some(&workspace_id),
        Some(&plugin_id),
        "workspace.read",
        "IO_ERROR",
        Some("failed to open /Users/alice/ws/notes/a.txt"),
    );
    logger.log_startup(
        "warn",
        &workspace_id,
        &plugin_id,
        "page_ready",
        12,
        Some(r"slow load C:\Users\bob\AppData\Local\cogx\page.html"),
        1_700_000_000_000,
    );
    logger.flush();

    let startup_lines = read_all_lines(&root)?;
    assert_eq!(startup_lines.len(), 1);
    assert!(startup_lines[0].contains("<path>/page.html"));
    assert!(!startup_lines[0].contains("bob"));

    let mut system_lines: Vec<String> = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        for line in text.lines() {
            if !line.trim().is_empty() {
                system_lines.push(line.to_string());
            }
        }
    }
    assert_eq!(system_lines.len(), 1);
    assert!(system_lines[0].contains("<path>/a.txt"));
    assert!(!system_lines[0].contains("alice"));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：队列满累计的丢弃计数由写线程写成一条 log.dropped 摘要并清零。
#[test]
fn writes_dropped_summary_and_resets_counter() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("log-dropped")?;
    let dropped = Arc::new(AtomicU64::new(3));
    let mut sink = LogSink::new();
    write_dropped_summary(&root, &dropped, &mut sink);
    sink.flush_all();
    assert_eq!(dropped.load(Ordering::Relaxed), 0);
    let mut found = false;
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        for line in text.lines() {
            let record: serde_json::Value = serde_json::from_str(line)?;
            if record["event"] == "log.dropped" {
                assert_eq!(record["type"], "system");
                assert_eq!(record["level"], "warn");
                assert_eq!(record["result"], "DROPPED");
                assert!(record["message"].as_str().unwrap_or("").contains('3'));
                found = true;
            }
        }
    }
    assert!(found);
    // 计数已清零时再次调用不写任何记录。
    write_dropped_summary(&root, &dropped, &mut sink);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
