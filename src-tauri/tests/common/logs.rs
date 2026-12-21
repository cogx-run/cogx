use std::fs;

use serde_json::Value;

pub fn read_startup_logs(log_root: &std::path::Path) -> anyhow::Result<Vec<Value>> {
    cogx_core::logs::flush_root(log_root);
    let directory = log_root.join("startup");
    let entries = fs::read_dir(&directory)?;
    let mut records: Vec<Value> = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            records.push(serde_json::from_str::<Value>(line)?);
        }
    }
    Ok(records)
}

pub fn has_log_record(records: &[Value], plugin_id: &str, phase: &str) -> bool {
    for record in records {
        let same_plugin =
            record.get("plugin_id").and_then(|value| value.as_str()) == Some(plugin_id);
        let same_phase = record.get("phase").and_then(|value| value.as_str()) == Some(phase);
        if same_plugin && same_phase {
            return true;
        }
    }
    false
}

pub fn count_log_records(records: &[Value], plugin_id: &str, phase: &str) -> usize {
    let mut count = 0usize;
    for record in records {
        let same_plugin =
            record.get("plugin_id").and_then(|value| value.as_str()) == Some(plugin_id);
        let same_phase = record.get("phase").and_then(|value| value.as_str()) == Some(phase);
        if same_plugin && same_phase {
            count += 1;
        }
    }
    count
}

pub fn read_system_logs(log_root: &std::path::Path) -> anyhow::Result<Vec<Value>> {
    cogx_core::logs::flush_root(log_root);
    let mut records: Vec<Value> = Vec::new();
    for entry in fs::read_dir(log_root)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            records.push(serde_json::from_str::<Value>(line)?);
        }
    }
    Ok(records)
}

pub fn has_error_log(records: &[Value], plugin_id: &str, phase: &str, message_part: &str) -> bool {
    for record in records {
        let same_plugin =
            record.get("plugin_id").and_then(|value| value.as_str()) == Some(plugin_id);
        let same_phase = record.get("phase").and_then(|value| value.as_str()) == Some(phase);
        let same_level = record.get("level").and_then(|value| value.as_str()) == Some("error");
        let message = record
            .get("message")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if same_plugin && same_phase && same_level && message.contains(message_part) {
            return true;
        }
    }
    false
}
