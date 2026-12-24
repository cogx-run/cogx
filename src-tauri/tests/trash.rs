// 回收站宿主 API 集成测试：覆盖软删除、列表体积、复原、冲突保护、彻底删除与清空。

mod common;

use std::fs;
use std::path::Path;

use anyhow::Context;
use common::TempEnv;
use common::connect_ws;
use common::request;
use serde_json::Value;
use serde_json::json;

// 在工作区根下写测试文件（自动创建父目录）。
fn write_workspace_file(workspace: &Path, relative: &str, content: &[u8]) -> anyhow::Result<()> {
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

// 覆盖：宿主 API 软删除文件进回收站、列表可见体积、复原回原路径、冲突拒绝、彻底删除与清空。
#[tokio::test]
async fn host_api_trash_lifecycle() -> anyhow::Result<()> {
    let env = TempEnv::create("trash-api")?;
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

    write_workspace_file(&env.workspace, "notes/todo.md", b"hello")?;
    let deleted = request(
        &mut host,
        2,
        &host_token,
        "trash.soft_delete",
        json!({ "workspace_id": "w-00", "path": "notes/todo.md" }),
    )
    .await?;
    assert_eq!(deleted["ok"], true);
    let entry = &deleted["result"]["entry"];
    let trash_name = entry["trash_name"]
        .as_str()
        .map(|value| value.to_string())
        .unwrap_or_default();
    assert!(trash_name.ends_with("_todo.md"));
    assert_eq!(entry["original_path"], "notes/todo.md");
    assert_eq!(entry["is_directory"], false);
    assert_eq!(entry["size_bytes"], 5);
    assert!(!env.workspace.join("notes").join("todo.md").exists());

    let listed = request(
        &mut host,
        3,
        &host_token,
        "trash.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(listed["ok"], true);
    assert_eq!(
        listed["result"]["entries"].as_array().map(|v| v.len()),
        Some(1)
    );
    let listed_total: u64 = listed["result"]["entries"]
        .as_array()
        .context("trash entries")?
        .iter()
        .map(|item| item["size_bytes"].as_u64().unwrap_or(0))
        .sum();
    assert_eq!(listed_total, 5);
    assert_eq!(listed["result"]["warn_bytes"], 100 * 1024 * 1024);

    // 原父目录缺失时复原会自动重建
    fs::remove_dir_all(env.workspace.join("notes"))?;
    let restored = request(
        &mut host,
        4,
        &host_token,
        "trash.restore",
        json!({ "workspace_id": "w-00", "trash_name": trash_name }),
    )
    .await?;
    assert_eq!(restored["ok"], true);
    assert_eq!(
        restored["result"]["entry"]["original_path"],
        "notes/todo.md"
    );
    assert_eq!(
        fs::read(env.workspace.join("notes").join("todo.md"))?,
        b"hello"
    );
    let empty_list = request(
        &mut host,
        5,
        &host_token,
        "trash.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(empty_list["result"]["entries"], json!([]));

    // 原位置被占用时复原失败并保留条目
    let deleted_again = request(
        &mut host,
        6,
        &host_token,
        "trash.soft_delete",
        json!({ "workspace_id": "w-00", "path": "notes/todo.md" }),
    )
    .await?;
    let second_name = deleted_again["result"]["entry"]["trash_name"]
        .as_str()
        .map(|value| value.to_string())
        .unwrap_or_default();
    write_workspace_file(&env.workspace, "notes/todo.md", b"occupied")?;
    let conflict = request(
        &mut host,
        7,
        &host_token,
        "trash.restore",
        json!({ "workspace_id": "w-00", "trash_name": second_name }),
    )
    .await?;
    assert_eq!(conflict["ok"], false);
    assert_eq!(conflict["error"]["code"], "INVALID_ARGUMENT");
    assert_eq!(
        fs::read(env.workspace.join("notes").join("todo.md"))?,
        b"occupied"
    );

    // 彻底删除条目后列表为空
    let purged = request(
        &mut host,
        8,
        &host_token,
        "trash.purge",
        json!({ "workspace_id": "w-00", "trash_name": second_name }),
    )
    .await?;
    assert_eq!(purged["ok"], true);
    assert_eq!(purged["result"]["removed"], true);
    let purged_again = request(
        &mut host,
        9,
        &host_token,
        "trash.purge",
        json!({ "workspace_id": "w-00", "trash_name": second_name }),
    )
    .await?;
    assert_eq!(purged_again["result"]["removed"], false);

    // 清空回收站删除剩余条目
    write_workspace_file(&env.workspace, "b.txt", b"b")?;
    write_workspace_file(&env.workspace, "c.txt", b"c")?;
    let _ = request(
        &mut host,
        10,
        &host_token,
        "trash.soft_delete",
        json!({ "workspace_id": "w-00", "path": "b.txt" }),
    )
    .await?;
    let _ = request(
        &mut host,
        11,
        &host_token,
        "trash.soft_delete",
        json!({ "workspace_id": "w-00", "path": "c.txt" }),
    )
    .await?;
    let emptied = request(
        &mut host,
        12,
        &host_token,
        "trash.empty",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(emptied["ok"], true);
    assert_eq!(emptied["result"]["removed"], 2);
    let final_list: Value = request(
        &mut host,
        13,
        &host_token,
        "trash.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(final_list["result"]["entries"], json!([]));
    Ok(())
}
