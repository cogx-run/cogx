// 权限与 workspace API 集成测试：覆盖授权表、目录范围判定、即时撤回、软删回收站、配额与审计日志。

mod common;

use std::fs;

use anyhow::Context;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::read_system_logs;
use common::recv_response;
use common::request;
use common::request_with_payload;
use common::send_request_binary;
use serde_json::Value;
use serde_json::json;

// 在工作区根写入测试文件（自动创建父目录）。
fn write_workspace_file(
    workspace: &std::path::Path,
    relative: &str,
    content: &[u8],
) -> anyhow::Result<()> {
    let mut target = workspace.to_path_buf();
    for segment in relative.split('/') {
        target.push(segment);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, content)?;
    Ok(())
}

// 覆盖：未授权读写列删被拒带 action_url；授权后范围生效；撤回后立刻被拒；软删进回收站；配额同步。
#[tokio::test]
async fn workspace_permissions_grants_revocation_trash_quota_and_audit() -> anyhow::Result<()> {
    let env = TempEnv::create("workspace-api")?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let _server = env.start_with_timeout(5).await?;
    let port = _server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let plugin_token = fetch_plugin_token(port, "alpha").await?;
    let mut host = connect_ws(port, &host_host).await?;
    let mut plugin = connect_ws(port, &host_host).await?;

    // 准备真实工作区文件：授权前先写好
    write_workspace_file(&env.workspace, "notes/a.txt", b"hello")?;
    write_workspace_file(&env.workspace, "private/secret.txt", b"secret")?;

    // 1. 默认未授权：根列表为空，读取指定目录返回 PERMISSION_DENIED 且不带跳转地址
    let default_root_list = request(
        &mut plugin,
        1,
        &plugin_token,
        "workspace.list",
        json!({ "path": "" }),
    )
    .await?;
    assert_eq!(default_root_list["ok"], true);
    assert_eq!(default_root_list["result"]["entries"], json!([]));

    let denied_read = request(
        &mut plugin,
        2,
        &plugin_token,
        "workspace.read",
        json!({ "path": "notes/a.txt" }),
    )
    .await?;
    assert_eq!(denied_read["ok"], false);
    assert_eq!(denied_read["error"]["code"], "PERMISSION_DENIED");
    assert!(denied_read["error"].get("action_url").is_none());
    let denied_list = request(
        &mut plugin,
        3,
        &plugin_token,
        "workspace.list",
        json!({ "path": "notes" }),
    )
    .await?;
    assert_eq!(denied_list["error"]["code"], "PERMISSION_DENIED");

    // 2. 宿主读取默认授权记录：未授权 + 默认配额 1024 MB
    let fetched = request(
        &mut host,
        1,
        &host_token,
        "permission.get",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha" }),
    )
    .await?;
    assert_eq!(fetched["ok"], true);
    let record = &fetched["result"]["record"];
    assert_eq!(record["network"], json!([]));
    assert_eq!(record["workspace"]["read"], json!([]));
    assert_eq!(record["workspace"]["write"], json!([]));
    assert_eq!(record["quota_mb"], 1024);

    // 3. 授予 notes 的 read 权限并校验落盘
    let granted = request(
        &mut host,
        2,
        &host_token,
        "permission.set_workspace",
        json!({
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "access": "read",
            "path": "notes",
            "allowed": true
        }),
    )
    .await?;
    assert_eq!(granted["ok"], true);
    assert_eq!(
        granted["result"]["record"]["workspace"]["read"],
        json!(["notes"])
    );
    let auth_path = env
        .workspace
        .join(".cogx")
        .join("auth")
        .join("local.alpha.json");
    let saved: Value = serde_json::from_str(&fs::read_to_string(&auth_path)?)?;
    assert_eq!(saved["workspace"]["read"], json!(["notes"]));
    assert_eq!(saved["workspace"]["write"], json!([]));

    // 4. 只读授权：根列表只露出 notes，read 成功，越权目录与写入删除被拒
    let root_list = request(
        &mut plugin,
        4,
        &plugin_token,
        "workspace.list",
        json!({ "path": "" }),
    )
    .await?;
    assert_eq!(root_list["ok"], true);
    let entries = root_list["result"]["entries"]
        .as_array()
        .context("root entries")?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["path"], "notes");
    assert_eq!(entries[0]["is_directory"], true);
    let read_ok = request(
        &mut plugin,
        5,
        &plugin_token,
        "workspace.read",
        json!({ "path": "notes/a.txt" }),
    )
    .await?;
    assert_eq!(read_ok["ok"], true);
    assert_eq!(read_ok["result"]["content"], "hello");
    let read_denied = request(
        &mut plugin,
        6,
        &plugin_token,
        "workspace.read",
        json!({ "path": "private/secret.txt" }),
    )
    .await?;
    assert_eq!(read_denied["error"]["code"], "PERMISSION_DENIED");
    let write_denied = request(
        &mut plugin,
        7,
        &plugin_token,
        "workspace.write",
        json!({ "path": "notes/b.txt", "content": "nope" }),
    )
    .await?;
    assert_eq!(write_denied["error"]["code"], "PERMISSION_DENIED");
    let delete_denied = request(
        &mut plugin,
        8,
        &plugin_token,
        "workspace.delete",
        json!({ "path": "notes/a.txt" }),
    )
    .await?;
    assert_eq!(delete_denied["error"]["code"], "PERMISSION_DENIED");
    assert!(env.workspace.join("notes").join("a.txt").exists());

    // 5. 追加 write 授权：目录自动创建、文本与二进制写入、软删除与回收站复原
    let write_granted = request(
        &mut host,
        3,
        &host_token,
        "permission.set_workspace",
        json!({
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "access": "write",
            "path": "notes",
            "allowed": true
        }),
    )
    .await?;
    assert_eq!(write_granted["ok"], true);
    assert_eq!(
        write_granted["result"]["record"]["workspace"]["write"],
        json!(["notes"])
    );
    let written = request(
        &mut plugin,
        9,
        &plugin_token,
        "workspace.write",
        json!({ "path": "notes/sub/b.txt", "content": "world" }),
    )
    .await?;
    assert_eq!(written["ok"], true);
    assert_eq!(written["result"]["ok"], true);
    assert_eq!(
        fs::read_to_string(env.workspace.join("notes").join("sub").join("b.txt"))?,
        "world"
    );

    send_request_binary(
        &mut plugin,
        10,
        &plugin_token,
        "workspace.write",
        json!({ "path": "notes/bin.dat", "content_type": "binary" }),
        &[0, 255, 1],
    )
    .await?;
    let (binary_write, _pushes) = recv_response(&mut plugin, 10).await?;
    assert_eq!(binary_write["ok"], true);
    let (binary_read, payload) = request_with_payload(
        &mut plugin,
        11,
        &plugin_token,
        "workspace.read",
        json!({ "path": "notes/bin.dat", "response_type": "binary" }),
    )
    .await?;
    assert_eq!(binary_read["ok"], true);
    assert_eq!(binary_read["result"]["byte_length"], 3);
    assert_eq!(payload, vec![0, 255, 1]);

    let listed_notes = request(
        &mut plugin,
        12,
        &plugin_token,
        "workspace.list",
        json!({ "path": "notes" }),
    )
    .await?;
    let note_entries = listed_notes["result"]["entries"]
        .as_array()
        .context("notes entries")?;
    let note_paths: Vec<&str> = note_entries
        .iter()
        .filter_map(|item| item["path"].as_str())
        .collect();
    assert_eq!(
        note_paths,
        vec!["notes/a.txt", "notes/bin.dat", "notes/sub"]
    );

    let deleted = request(
        &mut plugin,
        13,
        &plugin_token,
        "workspace.delete",
        json!({ "path": "notes/a.txt" }),
    )
    .await?;
    assert_eq!(deleted["ok"], true);
    assert!(!env.workspace.join("notes").join("a.txt").exists());
    // 删不存在的已授权路径视为成功
    let delete_missing = request(
        &mut plugin,
        14,
        &plugin_token,
        "workspace.delete",
        json!({ "path": "notes/missing.txt" }),
    )
    .await?;
    assert_eq!(delete_missing["ok"], true);

    let trash_list = request(
        &mut host,
        4,
        &host_token,
        "trash.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let trash_entries = trash_list["result"]["entries"]
        .as_array()
        .context("trash entries")?;
    let entry = trash_entries
        .iter()
        .find(|item| item["original_path"] == "notes/a.txt")
        .context("trashed file entry")?;
    let trash_name = entry["trash_name"].as_str().context("trash name")?;
    let restored = request(
        &mut host,
        5,
        &host_token,
        "trash.restore",
        json!({ "workspace_id": "w-00", "trash_name": trash_name }),
    )
    .await?;
    assert_eq!(restored["ok"], true);
    assert_eq!(
        fs::read(env.workspace.join("notes").join("a.txt"))?,
        b"hello"
    );

    // 6. 调整配额：插件 storage.usage 立即读到新配额（2 MB）
    let quota_set = request(
        &mut host,
        6,
        &host_token,
        "permission.set_quota",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "quota_mb": 2 }),
    )
    .await?;
    assert_eq!(quota_set["ok"], true);
    assert_eq!(quota_set["result"]["record"]["quota_mb"], 2);
    let usage = request(&mut plugin, 15, &plugin_token, "storage.usage", json!({})).await?;
    assert_eq!(usage["ok"], true);
    assert_eq!(usage["result"]["quota"], 2 * 1024 * 1024);

    // 7. 撤回 read 授权：同一实例同一令牌下一次调用立刻被拒，实例仍可调用存储
    let revoked = request(
        &mut host,
        7,
        &host_token,
        "permission.set_workspace",
        json!({
            "workspace_id": "w-00",
            "plugin_id": "local.alpha",
            "access": "read",
            "path": "notes",
            "allowed": false
        }),
    )
    .await?;
    assert_eq!(revoked["ok"], true);
    assert_eq!(revoked["result"]["record"]["workspace"]["read"], json!([]));
    let after_revoke = request(
        &mut plugin,
        16,
        &plugin_token,
        "workspace.list",
        json!({ "path": "notes" }),
    )
    .await?;
    assert_eq!(after_revoke["ok"], false);
    assert_eq!(after_revoke["error"]["code"], "PERMISSION_DENIED");
    let storage_still_works = request(
        &mut plugin,
        17,
        &plugin_token,
        "storage.list",
        json!({ "path": "" }),
    )
    .await?;
    assert_eq!(storage_still_works["ok"], true);

    // 8. 审计日志：成功与拒绝都记录，路径只保留文件名，授权结果字段齐全
    let logs = read_system_logs(&env.logs)?;
    let mut found_read_ok = false;
    let mut found_read_denied = false;
    let mut found_storage_ok = false;
    for log in &logs {
        if log["event"] == "workspace.read"
            && log["result"] == "OK"
            && log["workspace_id"] == "w-00"
            && log["plugin_id"] == "local.alpha"
        {
            let message = log["message"].as_str().unwrap_or("");
            if message.contains("target=a.txt") && message.contains("auth=allowed") {
                assert!(!message.contains("notes/"));
                found_read_ok = true;
            }
        }
        if log["event"] == "workspace.read"
            && log["result"] == "PERMISSION_DENIED"
            && log["workspace_id"] == "w-00"
            && log["plugin_id"] == "local.alpha"
        {
            let message = log["message"].as_str().unwrap_or("");
            if message.contains("target=a.txt") && message.contains("auth=denied") {
                found_read_denied = true;
            }
        }
        if log["event"] == "storage.list"
            && log["result"] == "OK"
            && log["plugin_id"] == "local.alpha"
        {
            let message = log["message"].as_str().unwrap_or("");
            if message.contains("target=(root)") && message.contains("auth=not_required") {
                found_storage_ok = true;
            }
        }
    }
    assert!(found_read_ok, "successful workspace.read audit log missing");
    assert!(found_read_denied, "denied workspace.read audit log missing");
    assert!(found_storage_ok, "storage.list audit log missing");
    Ok(())
}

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
