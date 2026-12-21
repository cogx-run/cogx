use crate::common;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::read_system_logs;
use crate::common::request;
use serde_json::json;

// 覆盖：授权方法参数非法返回宿主 INVALID_ARGUMENT；非法目录/访问类型被拒。
#[tokio::test]
async fn permission_api_rejects_invalid_parameters() -> anyhow::Result<()> {
    let env = TempEnv::create("permission-invalid")?;
    env.set_open_on_startup(false)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;
    let opened = request(
        &mut host,
        1,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);

    let bad_access = request(
        &mut host,
        2,
        &host_token,
        "permission.set_workspace",
        json!({
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "access": "delete",
            "path": "notes",
            "allowed": true
        }),
    )
    .await?;
    assert_eq!(bad_access["ok"], false);
    assert_eq!(bad_access["error"]["code"], "INVALID_ARGUMENT");

    let bad_path = request(
        &mut host,
        3,
        &host_token,
        "permission.set_workspace",
        json!({
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "access": "read",
            "path": ".git",
            "allowed": true
        }),
    )
    .await?;
    assert_eq!(bad_path["ok"], false);
    assert_eq!(bad_path["error"]["code"], "INVALID_ARGUMENT");

    let bad_quota = request(
        &mut host,
        4,
        &host_token,
        "permission.set_quota",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "quota_mb": 0 }),
    )
    .await?;
    assert_eq!(bad_quota["ok"], false);
    assert_eq!(bad_quota["error"]["code"], "INVALID_ARGUMENT");

    let bad_host = request(
        &mut host,
        5,
        &host_token,
        "permission.set_network",
        json!({
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "host": "https://api.example.com",
            "allowed": true
        }),
    )
    .await?;
    assert_eq!(bad_host["ok"], false);
    assert_eq!(bad_host["error"]["code"], "INVALID_ARGUMENT");
    Ok(())
}

// 覆盖：宿主管理操作写入审计日志；缺失必填参数统一返回 INVALID_ARGUMENT 并记 warn 级别。
#[tokio::test]
async fn host_management_actions_write_audit_logs() -> anyhow::Result<()> {
    let env = TempEnv::create("host-audit")?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    env.set_open_on_startup(false)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let opened = request(
        &mut host,
        1,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    let renamed = request(
        &mut host,
        2,
        &host_token,
        "workspace.rename",
        json!({ "workspace_id": "w-00", "name": "renamed" }),
    )
    .await?;
    assert_eq!(renamed["ok"], true);
    let network = request(
        &mut host,
        3,
        &host_token,
        "permission.set_network",
        json!({
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "host": "example.com",
            "allowed": true
        }),
    )
    .await?;
    assert_eq!(network["ok"], true);
    let disabled = request(
        &mut host,
        4,
        &host_token,
        "plugin.set_enabled",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "enabled": false }),
    )
    .await?;
    assert_eq!(disabled["ok"], true);
    // 缺失必填参数返回 INVALID_ARGUMENT，并以 warn 级别记录日志。
    let invalid = request(
        &mut host,
        5,
        &host_token,
        "workspace.rename",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(invalid["ok"], false);
    assert_eq!(invalid["error"]["code"], "INVALID_ARGUMENT");
    let unregistered = request(
        &mut host,
        6,
        &host_token,
        "workspace.unregister",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(unregistered["ok"], true);

    let logs = read_system_logs(&env.logs)?;
    let mut renamed_found = false;
    let mut network_found = false;
    let mut enabled_found = false;
    let mut invalid_found = false;
    let mut unregistered_found = false;
    for log in &logs {
        if log["event"] == "workspace.manage"
            && log["result"] == "RENAMED"
            && log["workspace_id"] == "w-00"
        {
            renamed_found = true;
        }
        if log["event"] == "plugin.permission"
            && log["result"] == "NETWORK_UPDATED"
            && log["plugin_id"] == "local.alpha"
        {
            let message = log["message"].as_str().unwrap_or("");
            if message.contains("host=example.com") && message.contains("allowed=true") {
                network_found = true;
            }
        }
        if log["event"] == "plugin.manage"
            && log["result"] == "ENABLED_UPDATED"
            && log["plugin_id"] == "local.alpha"
        {
            enabled_found = true;
        }
        if log["event"] == "workspace.rename" && log["result"] == "INVALID_ARGUMENT" {
            assert_eq!(log["level"], "warn");
            invalid_found = true;
        }
        if log["event"] == "workspace.manage"
            && log["result"] == "UNREGISTERED"
            && log["workspace_id"] == "w-00"
        {
            unregistered_found = true;
        }
    }
    assert!(renamed_found, "workspace rename audit log missing");
    assert!(network_found, "permission network audit log missing");
    assert!(enabled_found, "plugin enabled audit log missing");
    assert!(invalid_found, "invalid argument warn log missing");
    assert!(unregistered_found, "workspace unregister audit log missing");
    Ok(())
}
