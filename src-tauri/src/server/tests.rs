use super::ServerConfig;
use super::start;
use crate::test_support::create_temp_root;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceRecord;
use cogx_core::file::write_atomic;
use std::fs;

// 覆盖：注入脚本缺失时服务启动直接失败，不降级运行。
#[tokio::test]
async fn start_fails_when_inject_script_missing() -> anyhow::Result<()> {
    let root = create_temp_root("server-missing-inject")?;
    let config = ServerConfig {
        host_root: root.join("host"),
        base_style_path: root.join("themes").join("cogx-base.css"),
        built_in_root: root.join("assets").join("plugins"),
        inject_script_path: root.join("missing.js"),
        ipc_inject_script_path: root.join("missing-ipc.js"),
        log_root: root.join("logs"),
        workspace_registry_path: root.join("workspaces.json"),
        import_cache_root: root.join("cache").join("import"),
        cache_root: root.join("cache"),
        settings_path: root.join("settings.json"),
        launchers_path: root.join("launchers.json"),
        default_language: cogx_core::contract::UiLanguage::ZhCn,
        sources_root: root.join("sources"),
        docs_root: root.join("assets").join("doc"),
        types_path: root.join("assets").join("plugin-api").join("cogx.d.ts"),
        state_sync_interval_ms: 0,
        state_sync_timeout_ms: 0,
        window_requests: None,
        app_handle: None,
    };
    let result = start(config).await;
    match result {
        Ok(_) => return Err(anyhow::anyhow!("start should fail without inject script")),
        Err(error) => {
            assert!(error.to_string().contains("inject script"));
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：随启动打开的工作区初始化失败时只记日志，服务继续运行。
#[tokio::test]
async fn start_logs_bad_workspace_and_keeps_service_running() -> anyhow::Result<()> {
    let root = create_temp_root("server-bad-workspace")?;
    let inject_path = root.join("inject.js");
    fs::write(&inject_path, "console.info('inject');")?;
    let ipc_inject_path = root.join("inject-ipc.js");
    fs::write(&ipc_inject_path, "console.info('ipc');")?;
    fs::create_dir_all(root.join("themes"))?;
    fs::write(
        root.join("themes").join("cogx-base.css"),
        ":root{--background:#ffffff}",
    )?;
    let workspace = root.join("workspace");
    let cogx_dir = workspace.join(".cogx");
    fs::create_dir_all(&cogx_dir)?;
    fs::write(cogx_dir.join("plugins"), "not a directory")?;
    let registry_path = root.join("workspaces.json");
    let records = vec![WorkspaceRecord {
        workspace_id: WorkspaceId::parse("w-00")?,
        name: "bad".to_string(),
        path: workspace.to_string_lossy().to_string(),
        last_opened_at: None,
    }];
    write_atomic(&registry_path, &serde_json::to_vec_pretty(&records)?)?;
    // 通过启动偏好条目显式打开损坏工作区，验证启动失败只记日志且服务继续运行。
    fs::write(
        root.join("settings.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "startup": {
                "open_control_center": false,
                "entries": [
                    { "enabled": true, "workspace_id": "w-00", "target": null }
                ]
            }
        }))?,
    )?;
    let config = ServerConfig {
        host_root: root.join("host"),
        base_style_path: root.join("themes").join("cogx-base.css"),
        built_in_root: root.join("assets").join("plugins"),
        inject_script_path: inject_path,
        ipc_inject_script_path: ipc_inject_path,
        log_root: root.join("logs"),
        workspace_registry_path: registry_path,
        import_cache_root: root.join("cache").join("import"),
        cache_root: root.join("cache"),
        settings_path: root.join("settings.json"),
        launchers_path: root.join("launchers.json"),
        default_language: cogx_core::contract::UiLanguage::ZhCn,
        sources_root: root.join("sources"),
        docs_root: root.join("assets").join("doc"),
        types_path: root.join("assets").join("plugin-api").join("cogx.d.ts"),
        state_sync_interval_ms: 0,
        state_sync_timeout_ms: 0,
        window_requests: None,
        app_handle: None,
    };
    let handle = start(config).await?;
    assert!(handle.port > 0);
    // 日志由写线程异步落盘，读取前先刷出队列避免竞态。
    handle.state.flush_logs();
    let mut found = false;
    for entry in fs::read_dir(root.join("logs"))? {
        let entry = entry?;
        if entry.path().extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        let text = fs::read_to_string(entry.path())?;
        if text.contains("workspace.open") && text.contains("INTERNAL") {
            found = true;
        }
    }
    assert!(found);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
