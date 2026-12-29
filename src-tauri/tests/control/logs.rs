use super::append_jsonl;
use crate::common;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::request;
use anyhow::Context;
use serde_json::Value;
use serde_json::json;
use std::fs;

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
            "phase": "plugin_api_ready",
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

    // 数据报告应读出启动阶段，显式采样时写入 usage 日志
    let report = request(
        &mut host,
        1,
        &host_token,
        "data.report",
        json!({ "workspace_id": "w-00", "record_usage": true }),
    )
    .await?;
    let alpha = report["result"]["report"]["plugins"]
        .as_array()
        .context("report plugins")?
        .iter()
        .find(|item| item["plugin_id"] == "local.alpha")
        .context("alpha data entry missing")?;
    // 最近一次启动只聚合同一 started_at 批次的阶段，2020 旧日志不混入。
    let phases = alpha["startup_phases"]
        .as_array()
        .context("startup phases")?;
    assert_eq!(phases.len(), 1);
    assert_eq!(phases[0]["phase"], "token_ready");

    // 按错误级别 + 插件筛选
    let query = request(
        &mut host,
        2,
        &host_token,
        "log.list",
        json!({
            "filter": {
                "log_type": "system",
                "levels": ["error"],
                "workspace_id": "w-00",
                "plugin_id": "local.alpha"
            },
            "page": 1,
            "page_size": 100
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
        "log.list",
        json!({ "filter": { "log_type": "usage", "plugin_id": "local.alpha" } }),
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
            "filter": {
                "log_type": "system",
                "levels": ["error"],
                "workspace_id": "w-00",
                "plugin_id": "local.alpha"
            }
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

    // 按完整筛选逐条清理：只删 old_system 中的 error 行，未匹配的 info 行与 startup 日志保留
    let cleanup = request(
        &mut host,
        5,
        &host_token,
        "log.cleanup",
        json!({
            "filter": {
                "log_type": "system",
                "levels": ["error"],
                "workspace_id": "w-00",
                "plugin_id": "local.alpha"
            }
        }),
    )
    .await?;
    assert_eq!(cleanup["ok"], true);
    assert_eq!(cleanup["result"]["deleted_entries"], 1);
    assert_eq!(cleanup["result"]["deleted_files"], 0);
    assert!(old_system.exists());
    let remaining_old = fs::read_to_string(&old_system)?;
    assert_eq!(remaining_old.lines().count(), 1);
    assert!(remaining_old.contains("custom.ok"));
    assert!(!remaining_old.contains("custom.fail"));
    assert!(old_startup.exists());

    // 再清理剩余匹配行：整文件清空并删除文件
    let cleanup_rest = request(
        &mut host,
        6,
        &host_token,
        "log.cleanup",
        json!({ "filter": { "log_type": "system", "workspace_id": "w-00", "plugin_id": "local.alpha" } }),
    )
    .await?;
    assert_eq!(cleanup_rest["ok"], true);
    assert_eq!(cleanup_rest["result"]["deleted_entries"], 1);
    assert_eq!(cleanup_rest["result"]["deleted_files"], 1);
    assert!(!old_system.exists());
    assert!(old_startup.exists());

    // 非法日期被拒
    let invalid_cleanup = request(
        &mut host,
        7,
        &host_token,
        "log.cleanup",
        json!({ "filter": { "from_date": "2026-13-01" } }),
    )
    .await?;
    assert_eq!(invalid_cleanup["ok"], false);
    assert_eq!(invalid_cleanup["error"]["code"], "INVALID_ARGUMENT");

    // 非法日志类型被拒
    let invalid_query = request(
        &mut host,
        8,
        &host_token,
        "log.list",
        json!({ "filter": { "log_type": "unknown" } }),
    )
    .await?;
    assert_eq!(invalid_query["ok"], false);
    assert_eq!(invalid_query["error"]["code"], "INVALID_ARGUMENT");
    Ok(())
}
