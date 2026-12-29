//! 启动耗时查询：读取工作区或单个插件最近一次启动的各阶段耗时。

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;

use serde_json::Value;

use crate::contract::PluginId;
use crate::contract::StartupPhaseView;
use crate::contract::WorkspaceId;
use crate::error::CogxError;
use cogx_fs as fs;

use super::LogKind;
use super::reader::collect_log_files;
use super::reader::json_string;

/// 一次性读取工作区全部插件最近一次启动的各阶段耗时（按阶段顺序返回）。
///
/// 思路：从最新的 startup 日志倒序扫描，按插件用最新一条匹配记录确定本次启动的
/// `started_at` 批次，再只收集同批次的各阶段；旧日志缺少 `started_at` 时退回按阶段去重。
pub fn latest_startup_phases_by_plugin(
    root: &Path,
    workspace_id: &WorkspaceId,
) -> anyhow::Result<HashMap<PluginId, Vec<StartupPhaseView>>> {
    let files = collect_log_files(root, Some(LogKind::Startup))?;
    let mut phases_by_plugin: HashMap<PluginId, Vec<StartupPhaseView>> = HashMap::new();
    let mut resolved_batches: HashMap<PluginId, Option<i64>> = HashMap::new();
    for file in &files {
        let text = match fs::read_to_string(&file.path) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to read startup log {}: {error}",
                    file.path.display()
                ))
                .into());
            }
        };
        for line in text.lines().rev() {
            if line.trim().is_empty() {
                continue;
            }
            let Ok(record) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let record_workspace = json_string(&record, "workspace_id");
            if record_workspace.as_deref() != Some(workspace_id.as_str()) {
                continue;
            }
            let Some(record_plugin) = json_string(&record, "plugin_id") else {
                continue;
            };
            let Ok(plugin_id) = PluginId::parse(&record_plugin) else {
                continue;
            };
            let Some(phase) = json_string(&record, "phase") else {
                continue;
            };
            if !resolved_batches.contains_key(&plugin_id) {
                let started_at = record.get("started_at").and_then(Value::as_i64);
                resolved_batches.insert(plugin_id.clone(), started_at);
            }
            let batch_started_at = resolved_batches.get(&plugin_id).copied().flatten();
            if let Some(expected) = batch_started_at
                && record.get("started_at").and_then(Value::as_i64) != Some(expected)
            {
                continue;
            }
            let phases = phases_by_plugin.entry(plugin_id).or_default();
            if phases.iter().any(|item| item.phase == phase) {
                continue;
            }
            phases.push(StartupPhaseView {
                phase,
                elapsed_ms: record
                    .get("elapsed_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                level: json_string(&record, "level").unwrap_or_else(|| "info".to_string()),
                message: json_string(&record, "message"),
                time: json_string(&record, "time").unwrap_or_default(),
            });
        }
    }
    for phases in phases_by_plugin.values_mut() {
        phases.reverse();
    }
    Ok(phases_by_plugin)
}

/// 读取单个插件最近一次启动的各阶段耗时（按阶段顺序返回）。
pub fn latest_startup_phases(
    root: &Path,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> anyhow::Result<Vec<StartupPhaseView>> {
    let mut all = latest_startup_phases_by_plugin(root, workspace_id)?;
    Ok(all.remove(plugin_id).unwrap_or_default())
}
