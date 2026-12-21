// 批次 9 控制中心集成测试：启动偏好、数据/残留/缓存管理、日志导出清理与通知确认窗口。

mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::Context;
use cogx_core::ImportKind;
use cogx_core::contract::FrameKind;
use cogx_core::create_session;
use cogx_tauri::window::WindowRequest;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::read_system_logs;
use common::recv_json;
use common::recv_response;
use common::recv_wire;
use common::request;
use common::send_request;
use serde_json::Value;
use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;

// 读取下一条窗口请求，超时 2 秒。
async fn recv_window_request(
    receiver: &mut UnboundedReceiver<WindowRequest>,
) -> anyhow::Result<WindowRequest> {
    let next = tokio::time::timeout(Duration::from_secs(2), receiver.recv())
        .await
        .context("timed out waiting for window request")?;
    next.context("window request channel closed")
}

// 清空启动阶段排入队列的窗口请求。
fn drain_window_requests(receiver: &mut UnboundedReceiver<WindowRequest>) {
    while receiver.try_recv().is_ok() {}
}

// 向指定 JSONL 文件追加一条 JSON 记录（自动创建父目录）。
fn append_jsonl(path: &Path, record: Value) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut text = fs::read_to_string(path).unwrap_or_default();
    text.push_str(&serde_json::to_string(&record)?);
    text.push('\n');
    fs::write(path, text)?;
    Ok(())
}

// 覆盖：恢复上次工作区与直接打开控制中心两种偏好决定启动打开行为。
#[tokio::test]
async fn startup_preferences_decide_startup_windows() -> anyhow::Result<()> {
    // 场景一：默认恢复上次工作区（即使未勾选“随 CogX 启动”也会唤醒最后使用的工作区）
    let restore_env = TempEnv::create("startup-restore")?;
    restore_env.set_startup_record(false, Some(1_000))?;
    let (restore_server, mut restore_rx) = restore_env.start_with_windows(5).await?;
    let first = recv_window_request(&mut restore_rx).await?;
    match first {
        WindowRequest::OpenWorkspace { workspace_id, .. } => {
            assert_eq!(workspace_id.as_str(), "w-00");
        }
        other => return Err(anyhow::anyhow!("unexpected startup request: {other:?}")),
    }
    assert!(!restore_server.state.should_open_startup_control());
    let workspaces = restore_server.state.list_workspaces()?;
    assert_eq!(workspaces.len(), 1);
    assert!(workspaces[0].open);

    // 场景二：直接打开控制中心且关闭批量拉起，不打开任何工作区
    let control_env = TempEnv::create("startup-control")?;
    control_env.set_startup_record(true, Some(1_000))?;
    control_env.write_settings(&json!({
        "startup_mode": "open_control_center",
        "batch_startup_enabled": false
    }))?;
    let (control_server, mut control_rx) = control_env.start_with_windows(5).await?;
    assert!(control_server.state.should_open_startup_control());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(control_rx.try_recv().is_err());
    let control_workspaces = control_server.state.list_workspaces()?;
    assert_eq!(control_workspaces.len(), 1);
    assert!(!control_workspaces[0].open);

    // 场景三：直接打开控制中心但开启批量拉起，仍按登记顺序打开“随 CogX 启动”的工作区
    let batch_env = TempEnv::create("startup-batch")?;
    batch_env.set_startup_record(true, None)?;
    batch_env.write_settings(&json!({
        "startup_mode": "open_control_center",
        "batch_startup_enabled": true
    }))?;
    let (batch_server, mut batch_rx) = batch_env.start_with_windows(5).await?;
    assert!(batch_server.state.should_open_startup_control());
    let batch_first = recv_window_request(&mut batch_rx).await?;
    assert!(matches!(batch_first, WindowRequest::OpenWorkspace { .. }));
    Ok(())
}

// 覆盖：全局设置读写接口与工作区“随 CogX 启动”开关。
#[tokio::test]
async fn settings_and_workspace_startup_toggle_api() -> anyhow::Result<()> {
    let env = TempEnv::create("settings-api")?;
    env.set_open_on_startup(false)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let initial = request(&mut host, 1, &host_token, "settings.get", json!({})).await?;
    assert_eq!(initial["ok"], true);
    assert_eq!(
        initial["result"]["settings"]["startup_mode"],
        "restore_last_workspace"
    );
    assert_eq!(initial["result"]["settings"]["batch_startup_enabled"], true);

    let updated = request(
        &mut host,
        2,
        &host_token,
        "settings.set",
        json!({ "startup_mode": "open_control_center", "batch_startup_enabled": false }),
    )
    .await?;
    assert_eq!(updated["ok"], true);
    assert_eq!(
        updated["result"]["settings"]["startup_mode"],
        "open_control_center"
    );
    assert_eq!(
        updated["result"]["settings"]["batch_startup_enabled"],
        false
    );
    let saved: Value = serde_json::from_str(&fs::read_to_string(env.settings_path())?)?;
    assert_eq!(saved["startup_mode"], "open_control_center");
    assert_eq!(saved["batch_startup_enabled"], false);

    let bad_mode = request(
        &mut host,
        3,
        &host_token,
        "settings.set",
        json!({ "startup_mode": "unknown" }),
    )
    .await?;
    assert_eq!(bad_mode["ok"], false);
    assert_eq!(bad_mode["error"]["code"], "INVALID_ARGUMENT");

    let toggled = request(
        &mut host,
        4,
        &host_token,
        "workspace.set_open_on_startup",
        json!({ "workspace_id": "w-00", "open_on_startup": true }),
    )
    .await?;
    assert_eq!(toggled["ok"], true);
    assert_eq!(toggled["result"]["workspace"]["open_on_startup"], true);
    let list = request(&mut host, 5, &host_token, "workspace.list", json!({})).await?;
    assert_eq!(list["result"]["workspaces"][0]["open_on_startup"], true);
    Ok(())
}

// 覆盖：数据报告与 usage 日志、残留扫描与单类/一键清理、缓存列表与清理。
#[tokio::test]
async fn data_residual_and_cache_management_api() -> anyhow::Result<()> {
    let env = TempEnv::create("control-data")?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let cogx_dir = env.workspace.join(".cogx");
    fs::create_dir_all(cogx_dir.join("storage").join("local.alpha"))?;
    fs::write(
        cogx_dir
            .join("storage")
            .join("local.alpha")
            .join("data.bin"),
        b"0123456789",
    )?;
    fs::create_dir_all(cogx_dir.join("storage").join("local.ghost"))?;
    fs::write(
        cogx_dir
            .join("storage")
            .join("local.ghost")
            .join("data.bin"),
        b"123456",
    )?;
    fs::create_dir_all(cogx_dir.join("auth"))?;
    fs::write(
        cogx_dir.join("auth").join("local.ghost.json"),
        b"{\"quota_mb\":1024}",
    )?;
    fs::create_dir_all(cogx_dir.join("config"))?;
    fs::write(
        cogx_dir.join("config").join("local.ghost.json"),
        b"{\"a\":1}",
    )?;
    fs::create_dir_all(cogx_dir.join("backups").join("local.ghost"))?;
    fs::write(
        cogx_dir.join("backups").join("local.ghost").join("old.txt"),
        b"old",
    )?;

    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    // 数据报告：alpha 代码与数据占用、配额默认 1024 MB、写入 usage 日志
    let report_resp = request(
        &mut host,
        1,
        &host_token,
        "workspace.data_report",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(report_resp["ok"], true);
    let plugins = report_resp["result"]["report"]["plugins"]
        .as_array()
        .context("report plugins")?;
    let alpha = plugins
        .iter()
        .find(|item| item["plugin_id"] == "local.alpha")
        .context("alpha data entry missing")?;
    assert_eq!(alpha["data_bytes"], 10);
    assert!(alpha["code_bytes"].as_u64().unwrap_or(0) > 0);
    assert_eq!(alpha["quota_bytes"], 1024 * 1024 * 1024);
    assert!(alpha["last_write_at"].is_number());
    assert_eq!(report_resp["result"]["report"]["total_data_bytes"], 10);
    server.state.flush_logs();
    let usage_dir = env.logs.join("usage");
    assert!(usage_dir.is_dir());
    let mut usage_found = false;
    for entry in fs::read_dir(&usage_dir)? {
        let entry = entry?;
        let text = fs::read_to_string(entry.path())?;
        for line in text.lines() {
            let record: Value = serde_json::from_str(line)?;
            if record["plugin_id"] == "local.alpha" && record["data_bytes"] == 10 {
                assert_eq!(record["type"], "usage");
                assert!(record.get("cogx_memory_bytes").is_none());
                usage_found = true;
            }
        }
    }
    assert!(usage_found, "usage log snapshot missing");

    // 残留扫描：只列出未收藏的 ghost，alpha 不在其中
    let residual = request(
        &mut host,
        2,
        &host_token,
        "workspace.residual_list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let entries = residual["result"]["report"]["entries"]
        .as_array()
        .context("residual entries")?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["plugin_id"], "local.ghost");
    assert_eq!(entries[0]["has_storage"], true);
    assert_eq!(entries[0]["has_auth"], true);
    assert_eq!(entries[0]["has_config"], true);
    assert_eq!(entries[0]["has_backups"], true);
    assert_eq!(entries[0]["has_code"], false);
    assert!(entries[0]["size_bytes"].as_u64().unwrap_or(0) > 0);

    // 单类清理：重置配置、删除存储、清除授权
    let reset_config = request(
        &mut host,
        3,
        &host_token,
        "workspace.reset_config",
        json!({ "workspace_id": "w-00", "plugin_id": "local.ghost" }),
    )
    .await?;
    assert_eq!(reset_config["ok"], true);
    assert!(reset_config["result"]["freed_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(!cogx_dir.join("config").join("local.ghost.json").exists());

    let delete_storage = request(
        &mut host,
        4,
        &host_token,
        "workspace.delete_storage",
        json!({ "workspace_id": "w-00", "plugin_id": "local.ghost" }),
    )
    .await?;
    assert_eq!(delete_storage["ok"], true);
    assert_eq!(delete_storage["result"]["freed_bytes"], 6);
    assert!(!cogx_dir.join("storage").join("local.ghost").exists());

    let clear_auth = request(
        &mut host,
        5,
        &host_token,
        "workspace.clear_auth",
        json!({ "workspace_id": "w-00", "plugin_id": "local.ghost" }),
    )
    .await?;
    assert_eq!(clear_auth["ok"], true);
    assert!(!cogx_dir.join("auth").join("local.ghost.json").exists());

    // 一键清理：剩余备份也被清掉，收藏插件的存储不受影响
    let cleanup_all = request(
        &mut host,
        6,
        &host_token,
        "workspace.residual_cleanup_all",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(cleanup_all["ok"], true);
    assert_eq!(cleanup_all["result"]["plugin_count"], 1);
    assert!(cleanup_all["result"]["freed_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(!cogx_dir.join("backups").join("local.ghost").exists());
    assert!(cogx_dir.join("storage").join("local.alpha").exists());
    let residual_after = request(
        &mut host,
        7,
        &host_token,
        "workspace.residual_list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(residual_after["result"]["report"]["entries"], json!([]));

    // 收藏插件的“重置数据”：清空存储目录并同步内存占用
    let reset_alpha = request(
        &mut host,
        8,
        &host_token,
        "workspace.delete_storage",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha" }),
    )
    .await?;
    assert_eq!(reset_alpha["ok"], true);
    assert_eq!(reset_alpha["result"]["freed_bytes"], 10);
    assert!(!cogx_dir.join("storage").join("local.alpha").exists());
    let report_after = request(
        &mut host,
        9,
        &host_token,
        "workspace.data_report",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let alpha_after = report_after["result"]["report"]["plugins"]
        .as_array()
        .context("report plugins after reset")?
        .iter()
        .find(|item| item["plugin_id"] == "local.alpha")
        .context("alpha data entry missing after reset")?;
    assert_eq!(alpha_after["data_bytes"], 0);

    // 缓存管理：创建导入会话、列表展示、按会话清理
    let (staging_id, _meta) =
        create_session(&env.import_root(), ImportKind::Html, "demo.html", None, 100)?;
    fs::write(
        env.import_root().join(&staging_id).join("junk.bin"),
        b"1234",
    )?;
    let cache_list = request(&mut host, 10, &host_token, "cache.list", json!({})).await?;
    assert_eq!(cache_list["ok"], true);
    let sessions = cache_list["result"]["report"]["sessions"]
        .as_array()
        .context("cache sessions")?;
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0]["staging_id"], staging_id.as_str());
    assert_eq!(sessions[0]["source_name"], "demo.html");
    let cache_clean = request(
        &mut host,
        11,
        &host_token,
        "cache.clean",
        json!({ "staging_ids": [staging_id], "clear_all": false }),
    )
    .await?;
    assert_eq!(cache_clean["ok"], true);
    assert_eq!(cache_clean["result"]["removed_sessions"], 1);
    assert!(cache_clean["result"]["freed_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(!env.import_root().join(&staging_id).exists());
    let cache_empty = request(&mut host, 12, &host_token, "cache.list", json!({})).await?;
    assert_eq!(cache_empty["result"]["report"]["sessions"], json!([]));
    Ok(())
}

// 覆盖：日志按类型/级别/工作区/插件筛选、导出当前结果、按日期清理与启动阶段提取。
#[tokio::test]
async fn logs_query_export_cleanup_and_startup_phases() -> anyhow::Result<()> {
    let env = TempEnv::create("control-logs")?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let cogx_dir = env.workspace.join(".cogx");
    fs::create_dir_all(cogx_dir.join("storage").join("local.alpha"))?;
    fs::write(
        cogx_dir
            .join("storage")
            .join("local.alpha")
            .join("data.bin"),
        b"1234567890",
    )?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    // 写入可确定断言的旧日期日志与启动日志
    let old_system = env.logs.join("2020-01-01.jsonl");
    append_jsonl(
        &old_system,
        json!({
            "time": "2020-01-01T10:00:00.000Z",
            "level": "info",
            "type": "system",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "event": "custom.ok",
            "result": "OK"
        }),
    )?;
    append_jsonl(
        &old_system,
        json!({
            "time": "2020-01-01T10:00:01.000Z",
            "level": "error",
            "type": "system",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "event": "custom.fail",
            "result": "INTERNAL"
        }),
    )?;
    let old_startup = env.logs.join("startup").join("2020-01-01.jsonl");
    append_jsonl(
        &old_startup,
        json!({
            "time": "2020-01-01T09:00:00.000Z",
            "level": "info",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "phase": "cogx_api_ready",
            "elapsed_ms": 25
        }),
    )?;
    append_jsonl(
        &old_startup,
        json!({
            "time": "2020-01-01T09:00:01.000Z",
            "level": "warn",
            "type": "startup",
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "phase": "page_ready",
            "elapsed_ms": 90,
            "message": "slow"
        }),
    )?;

    // 数据报告应读出启动阶段与写入 usage 日志
    let report = request(
        &mut host,
        1,
        &host_token,
        "workspace.data_report",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let alpha = report["result"]["report"]["plugins"]
        .as_array()
        .context("report plugins")?
        .iter()
        .find(|item| item["plugin_id"] == "local.alpha")
        .context("alpha data entry missing")?;
    let phases = alpha["startup_phases"]
        .as_array()
        .context("startup phases")?;
    assert_eq!(phases.len(), 3);
    assert!(
        phases.iter().any(|item| item["phase"] == "token_ready"),
        "startup phases should include token_ready"
    );
    let api_phase = phases
        .iter()
        .find(|item| item["phase"] == "cogx_api_ready")
        .context("cogx_api_ready phase")?;
    assert_eq!(api_phase["elapsed_ms"], 25);
    let page_phase = phases
        .iter()
        .find(|item| item["phase"] == "page_ready")
        .context("page_ready phase")?;
    assert_eq!(page_phase["elapsed_ms"], 90);
    assert_eq!(page_phase["message"], "slow");

    // 按错误级别 + 插件筛选
    let query = request(
        &mut host,
        2,
        &host_token,
        "log.query",
        json!({
            "log_type": "system",
            "levels": ["error"],
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "limit": 100
        }),
    )
    .await?;
    assert_eq!(query["ok"], true);
    let entries = query["result"]["entries"]
        .as_array()
        .context("log entries")?;
    assert!(
        entries
            .iter()
            .any(|entry| entry["event"] == "custom.fail" && entry["log_type"] == "system")
    );
    for entry in entries {
        assert_eq!(entry["level"], "error");
        assert_eq!(entry["plugin_id"], "local.alpha");
    }

    // usage 快照日志可查询
    let usage_query = request(
        &mut host,
        3,
        &host_token,
        "log.query",
        json!({ "log_type": "usage", "plugin_id": "local.alpha" }),
    )
    .await?;
    let usage_entries = usage_query["result"]["entries"]
        .as_array()
        .context("usage entries")?;
    assert!(!usage_entries.is_empty());
    assert_eq!(usage_entries[0]["raw"]["data_bytes"], 10);

    // 导出当前筛选结果（错误日志）
    let export = request(
        &mut host,
        4,
        &host_token,
        "log.export",
        json!({
            "log_type": "system",
            "levels": ["error"],
            "workspace_id": "w-00",
            "plugin_id": "local.alpha"
        }),
    )
    .await?;
    assert_eq!(export["ok"], true);
    let export_count = export["result"]["count"].as_u64().context("export count")?;
    assert!(export_count >= 1);
    let export_path = export["result"]["path"].as_str().context("export path")?;
    let exported_text = fs::read_to_string(export_path)?;
    assert_eq!(exported_text.lines().count() as u64, export_count);
    for line in exported_text.lines() {
        let record: Value = serde_json::from_str(line)?;
        assert_eq!(record["level"], "error");
        assert_eq!(record["plugin_id"], "local.alpha");
    }

    // 按日期清理系统日志：2020-01-01 被删，startup 同日日志保留
    let cleanup = request(
        &mut host,
        5,
        &host_token,
        "log.cleanup",
        json!({ "log_type": "system", "before_date": "2020-01-02" }),
    )
    .await?;
    assert_eq!(cleanup["ok"], true);
    assert_eq!(cleanup["result"]["deleted_files"], 1);
    assert!(!old_system.exists());
    assert!(old_startup.exists());

    // 缺少日期范围被拒
    let invalid_cleanup = request(
        &mut host,
        6,
        &host_token,
        "log.cleanup",
        json!({ "log_type": "system" }),
    )
    .await?;
    assert_eq!(invalid_cleanup["ok"], false);
    assert_eq!(invalid_cleanup["error"]["code"], "INVALID_ARGUMENT");

    // 非法日志类型被拒
    let invalid_query = request(
        &mut host,
        7,
        &host_token,
        "log.query",
        json!({ "log_type": "unknown" }),
    )
    .await?;
    assert_eq!(invalid_query["ok"], false);
    assert_eq!(invalid_query["error"]["code"], "INVALID_ARGUMENT");
    Ok(())
}

// 覆盖：notify 合并/点击推送/限流日志与 confirm 应答、取消及实例结束自动取消。
#[tokio::test]
async fn notify_and_confirm_flow_and_rate_limit() -> anyhow::Result<()> {
    let env = TempEnv::create("notify-confirm")?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let (server, mut window_rx) = env.start_with_windows(5).await?;
    let port = server.port;
    drain_window_requests(&mut window_rx);
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let plugin_token = fetch_plugin_token(port, "alpha").await?;
    let mut host = connect_ws(port, &host_host).await?;
    let mut plugin = connect_ws(port, &host_host).await?;

    // 订阅 notify-click 并顺带把插件连接挂到实例上；保留事件不可被插件 emit
    let subscribed = request(
        &mut plugin,
        1,
        &plugin_token,
        "events.on",
        json!({ "id": 1, "callback_id": 1, "events": ["notify-click"] }),
    )
    .await?;
    assert_eq!(subscribed["ok"], true);
    let reserved_emit = request(
        &mut plugin,
        2,
        &plugin_token,
        "events.emit",
        json!({ "event": "notify-click", "data": {} }),
    )
    .await?;
    assert_eq!(reserved_emit["ok"], false);
    assert_eq!(reserved_emit["error"]["code"], "INVALID_ARGUMENT");

    // 第一次通知：创建通知卡窗
    let notify_first = request(
        &mut plugin,
        3,
        &plugin_token,
        "notify",
        json!({ "title": "番茄时钟", "body": "专注达成，休息一下", "data": { "round": 4 } }),
    )
    .await?;
    assert_eq!(notify_first["ok"], true);
    let notification_id = match recv_window_request(&mut window_rx).await? {
        WindowRequest::OpenNotification {
            notification_id,
            workspace_id,
            plugin_id,
            title,
            body,
            source_label,
            host_kind: _,
        } => {
            assert_eq!(workspace_id.as_str(), "w-00");
            assert_eq!(plugin_id.as_str(), "local.alpha");
            assert_eq!(title, "番茄时钟");
            assert_eq!(body, "专注达成，休息一下");
            assert!(source_label.contains("w-00") || source_label.contains("test"));
            assert!(source_label.contains("local.alpha"));
            notification_id
        }
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    };

    // 2 秒内再次通知：合并返回成功，不再创建新窗口
    let notify_second = request(
        &mut plugin,
        4,
        &plugin_token,
        "notify",
        json!({ "title": "合并通知", "body": "不应显示", "data": {} }),
    )
    .await?;
    assert_eq!(notify_second["ok"], true);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(window_rx.try_recv().is_err());

    // 点击通知：关闭窗口、聚焦插件并向插件推送 notify-click 原始 data
    let clicked = request(
        &mut host,
        1,
        &host_token,
        "notify.click",
        json!({ "notification_id": notification_id }),
    )
    .await?;
    assert_eq!(clicked["ok"], true);
    let (kind, push, _payload) = recv_wire(&mut plugin).await?;
    assert_eq!(kind, FrameKind::Push);
    assert_eq!(push["event"], "notify-click");
    assert_eq!(push["data"], json!({ "round": 4 }));
    let close_request = recv_window_request(&mut window_rx).await?;
    assert!(matches!(
        close_request,
        WindowRequest::CloseNotification { .. }
    ));
    let focus_request = recv_window_request(&mut window_rx).await?;
    assert!(matches!(focus_request, WindowRequest::FocusPlugin { .. }));

    // 通知限流：继续调用到窗口总量 15 次后，下一次返回 RATE_LIMITED
    let mut next_id = 5u64;
    for _ in 0..13 {
        let response = request(
            &mut plugin,
            next_id,
            &plugin_token,
            "notify",
            json!({ "title": "t", "body": "b" }),
        )
        .await?;
        assert_eq!(response["ok"], true);
        next_id += 1;
    }
    let limited = request(
        &mut plugin,
        next_id,
        &plugin_token,
        "notify",
        json!({ "title": "t", "body": "b" }),
    )
    .await?;
    assert_eq!(limited["ok"], false);
    assert_eq!(limited["error"]["code"], "RATE_LIMITED");
    next_id += 1;
    // 限流拒绝按窗口聚合记一条日志
    let logs = read_system_logs(&env.logs)?;
    let mut rate_log_found = false;
    for record in &logs {
        if record["event"] == "plugin.rate_limit"
            && record["result"] == "RATE_LIMITED"
            && record["plugin_id"] == "local.alpha"
        {
            let message = record["message"].as_str().unwrap_or("");
            if message.contains("method=notify") {
                rate_log_found = true;
            }
        }
    }
    assert!(rate_log_found, "rate limit aggregated log missing");
    // 首次超限同时向控制中心推一次提示，用于界面给出禁用按钮
    let mut alert_found = false;
    for _ in 0..6 {
        let push = recv_json(&mut host).await?;
        if push["event"] == "plugin-rate-limit"
            && push["sender"] == "CogX"
            && push["data"]["workspace_id"] == "w-00"
            && push["data"]["plugin_id"] == "local.alpha"
        {
            alert_found = true;
            break;
        }
    }
    assert!(alert_found, "rate limit alert push missing");

    // confirm：挂起等待，宿主应答后返回 confirmed = true
    send_request(
        &mut plugin,
        next_id,
        &plugin_token,
        "confirm",
        json!({
            "title": "删除记录",
            "message": "确定删除这条记录吗？",
            "confirm_text": "删除",
            "cancel_text": "取消"
        }),
    )
    .await?;
    let confirm_request_id = match recv_window_request(&mut window_rx).await? {
        WindowRequest::OpenConfirm {
            request_id,
            title,
            message,
            confirm_text,
            cancel_text,
            source_label,
            ..
        } => {
            assert_eq!(title, "删除记录");
            assert_eq!(message, "确定删除这条记录吗？");
            assert_eq!(confirm_text, "删除");
            assert_eq!(cancel_text, "取消");
            assert!(source_label.contains("local.alpha"));
            request_id
        }
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    };
    let responded = request(
        &mut host,
        2,
        &host_token,
        "confirm.respond",
        json!({ "request_id": confirm_request_id, "confirmed": true }),
    )
    .await?;
    assert_eq!(responded["result"]["resolved"], true);
    let (confirm_response, _pushes) = recv_response(&mut plugin, next_id).await?;
    assert_eq!(confirm_response["ok"], true);
    assert_eq!(confirm_response["result"]["confirmed"], true);
    let close_confirm = recv_window_request(&mut window_rx).await?;
    assert!(matches!(close_confirm, WindowRequest::CloseConfirm { .. }));
    next_id += 1;

    // 等待超过 500ms 节流间隔后发起第二次确认，应答 false
    tokio::time::sleep(Duration::from_millis(550)).await;
    send_request(
        &mut plugin,
        next_id,
        &plugin_token,
        "confirm",
        json!({ "title": "取消测试", "message": "点取消" }),
    )
    .await?;
    let second_confirm_id = match recv_window_request(&mut window_rx).await? {
        WindowRequest::OpenConfirm { request_id, .. } => request_id,
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    };
    let responded_false = request(
        &mut host,
        3,
        &host_token,
        "confirm.respond",
        json!({ "request_id": second_confirm_id, "confirmed": false }),
    )
    .await?;
    assert_eq!(responded_false["result"]["resolved"], true);
    let (cancel_response, _pushes) = recv_response(&mut plugin, next_id).await?;
    assert_eq!(cancel_response["result"]["confirmed"], false);
    let _close_confirm = recv_window_request(&mut window_rx).await?;
    next_id += 1;

    // 第三次确认挂起期间关闭插件：按取消返回并请求关闭确认窗
    tokio::time::sleep(Duration::from_millis(550)).await;
    send_request(
        &mut plugin,
        next_id,
        &plugin_token,
        "confirm",
        json!({ "title": "实例结束", "message": "插件被关闭" }),
    )
    .await?;
    let third_confirm_id = match recv_window_request(&mut window_rx).await? {
        WindowRequest::OpenConfirm { request_id, .. } => request_id,
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    let closed = request(
        &mut host,
        4,
        &host_token,
        "plugin.close",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha" }),
    )
    .await?;
    assert_eq!(closed["ok"], true);
    let (third_response, _pushes) = recv_response(&mut plugin, next_id).await?;
    assert_eq!(third_response["ok"], true);
    assert_eq!(third_response["result"]["confirmed"], false);
    let close_third = recv_window_request(&mut window_rx).await?;
    match close_third {
        WindowRequest::CloseConfirm { request_id } => {
            assert_eq!(request_id, third_confirm_id);
        }
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    }
    Ok(())
}
