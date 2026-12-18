use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;

/// 全局 JSONL 日志写入器：启动阶段耗时与系统错误日志。
#[derive(Debug)]
pub struct JsonlLogger {
    /// 日志根目录，系统日志落在根下、启动日志落在 `startup/` 子目录。
    root: PathBuf,
    /// 串行写锁，保证多线程追加时整行不交错。
    write_lock: Mutex<()>,
}

impl JsonlLogger {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            write_lock: Mutex::new(()),
        }
    }

    /// 写入一条启动阶段记录到 `logs/startup/YYYY-MM-DD.jsonl`。
    ///
    /// 日志是旁路：写失败不阻断业务，只在终端提示。
    pub fn log_startup(
        &self,
        level: &str,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        phase: &str,
        elapsed_ms: u64,
        message: Option<&str>,
    ) {
        let now = SystemTime::now();
        let (date, timestamp) = format_timestamp(now);
        let mut record = serde_json::json!({
            "time": timestamp,
            "level": level,
            "type": "startup",
            "workspace_id": workspace_id.as_str(),
            "plugin_id": plugin_id.as_str(),
            "phase": phase,
            "elapsed_ms": elapsed_ms,
        });
        if let Some(text) = message
            && let Some(object) = record.as_object_mut()
        {
            object.insert(
                "message".to_string(),
                serde_json::Value::String(text.to_string()),
            );
        }
        self.append_record("startup", &date, &record);
    }

    /// 日志根目录位置，供日志查询、导出与清理复用。
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// 写入一条占用指标快照到 `logs/usage/YYYY-MM-DD.jsonl`。
    ///
    /// 内存估算拿不到时 `memory_bytes` 输出 null；CogX 自身内存不写入该日志。
    #[allow(clippy::too_many_arguments)]
    pub fn log_usage(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        code_bytes: u64,
        data_bytes: u64,
        quota_bytes: u64,
        last_write_at: Option<i64>,
        memory_bytes: Option<u64>,
    ) {
        let now = SystemTime::now();
        let (date, timestamp) = format_timestamp(now);
        let record = serde_json::json!({
            "time": timestamp,
            "level": "info",
            "type": "usage",
            "workspace_id": workspace_id.as_str(),
            "plugin_id": plugin_id.as_str(),
            "code_bytes": code_bytes,
            "data_bytes": data_bytes,
            "quota_bytes": quota_bytes,
            "last_write_at": last_write_at,
            "memory_bytes": memory_bytes,
        });
        self.append_record("usage", &date, &record);
    }

    /// 写入一条系统错误日志到 `logs/YYYY-MM-DD.jsonl`。
    ///
    /// 日志是旁路：写失败不阻断业务，只在终端提示。
    pub fn log_system(
        &self,
        level: &str,
        workspace_id: Option<&WorkspaceId>,
        plugin_id: Option<&PluginId>,
        event: &str,
        result: &str,
        message: Option<&str>,
    ) {
        let now = SystemTime::now();
        let (date, timestamp) = format_timestamp(now);
        let mut record = serde_json::json!({
            "time": timestamp,
            "level": level,
            "type": "system",
            "workspace_id": workspace_id.map(|value| value.as_str()),
            "plugin_id": plugin_id.map(|value| value.as_str()),
            "event": event,
            "result": result,
        });
        if let Some(text) = message
            && let Some(object) = record.as_object_mut()
        {
            object.insert(
                "message".to_string(),
                serde_json::Value::String(text.to_string()),
            );
        }
        self.append_record("", &date, &record);
    }

    /// 串行写一行 JSONL；整行加换行一次性写入，避免多线程写入粘行。
    fn append_record(&self, relative_dir: &str, date: &str, record: &serde_json::Value) {
        let line = match serde_json::to_string(record) {
            Ok(value) => value,
            Err(_) => return,
        };
        let mut payload = line;
        payload.push('\n');
        let _guard = match self.write_lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let directory = if relative_dir.is_empty() {
            self.root.clone()
        } else {
            self.root.join(relative_dir)
        };
        if let Err(error) = fs::create_dir_all(&directory) {
            eprintln!("[cogx] failed to create log directory: {error}");
            return;
        }
        let path = directory.join(format!("{date}.jsonl"));
        let file = OpenOptions::new().create(true).append(true).open(&path);
        let mut file = match file {
            Ok(file) => file,
            Err(error) => {
                eprintln!("[cogx] failed to open log file: {error}");
                return;
            }
        };
        if let Err(error) = file.write_all(payload.as_bytes()) {
            eprintln!("[cogx] failed to write log record: {error}");
        }
    }
}

/// 把系统时间转成 UTC 日期与 ISO 时间戳，避免额外引入时间库。
pub fn format_timestamp(time: SystemTime) -> (String, String) {
    let duration = match time.duration_since(UNIX_EPOCH) {
        Ok(value) => value,
        Err(_) => {
            return (
                "1970-01-01".to_string(),
                "1970-01-01T00:00:00.000Z".to_string(),
            );
        }
    };
    let total_seconds = duration.as_secs();
    let seconds = i64::try_from(total_seconds).unwrap_or_default();
    let millis = duration.subsec_millis();
    let days = seconds.div_euclid(86_400);
    let remaining = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = remaining / 3600;
    let minute = (remaining % 3600) / 60;
    let second = remaining % 60;
    let date = format!("{year:04}-{month:02}-{day:02}");
    let timestamp = format!("{date}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z");
    (date, timestamp)
}

/// 从 1970-01-01 起的天数换算公历日期。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted / 146_097
    } else {
        (shifted - 146_096) / 146_097
    };
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let final_year = if month <= 2 { year + 1 } else { year };
    (final_year, month as u32, day as u32)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::JsonlLogger;
    use super::format_timestamp;
    use cogx_core::contract::PluginId;
    use cogx_core::contract::WorkspaceId;
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;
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

    // 覆盖：启动日志写入 startup 目录，字段与可选 message 正确输出。
    #[test]
    fn writes_startup_jsonl_records() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("log-write")?;
        let logger = JsonlLogger::new(root.clone());
        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_id = PluginId::parse("local.alpha")?;
        logger.log_startup("info", &workspace_id, &plugin_id, "token_ready", 0, None);
        logger.log_startup(
            "warn",
            &workspace_id,
            &plugin_id,
            "page_ready",
            12_345,
            Some("slow page load"),
        );

        let lines = read_all_lines(&root)?;
        assert_eq!(lines.len(), 2);
        let first: serde_json::Value = serde_json::from_str(&lines[0])?;
        assert_eq!(first["type"], "startup");
        assert_eq!(first["level"], "info");
        assert_eq!(first["workspace_id"], "w-00");
        assert_eq!(first["plugin_id"], "local.alpha");
        assert_eq!(first["phase"], "token_ready");
        assert_eq!(first["elapsed_ms"], 0);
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

    // 覆盖：多线程并发写日志时每条记录都是完整 JSON 行，不出现粘行。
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
                    );
                }
            }));
        }
        for handle in handles {
            if handle.join().is_err() {
                return Err(anyhow::anyhow!("log writer thread panicked"));
            }
        }
        let lines = read_all_lines(&root)?;
        assert_eq!(lines.len(), 40);
        for line in &lines {
            let record: serde_json::Value = serde_json::from_str(line)?;
            assert_eq!(record["type"], "startup");
        }
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
