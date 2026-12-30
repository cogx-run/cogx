use super::recv_window_request;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::request;
use cogx_tauri::window::WindowRequest;
use serde_json::Value;
use serde_json::json;
use std::fs;

// 覆盖：启动器列表、手动添加、更新覆盖、删除与内置项保护。
#[tokio::test]
async fn launcher_management_api() -> anyhow::Result<()> {
    let env = TempEnv::create("launcher-api")?;
    env.disable_startup_plugins()?;
    let demo_path = env.root.join("demo.exe");
    fs::write(&demo_path, "fake exe")?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    // 测试环境不扫描系统应用，列表只包含内置启动器
    let initial = request(&mut host, 1, &host_token, "launcher.list", json!({})).await?;
    assert_eq!(initial["ok"], true);
    let initial_list = initial["result"]["launchers"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("launcher list missing"))?;
    assert_eq!(initial_list.len(), 2);
    assert!(
        initial_list
            .iter()
            .any(|item| item["launcher_id"] == "explorer" && item["open_directory"] == true)
    );

    // 手动添加 exe：解析名称与类型，写入 launchers.json
    let added = request(
        &mut host,
        2,
        &host_token,
        "launcher.add",
        json!({ "path": demo_path.to_string_lossy() }),
    )
    .await?;
    assert_eq!(added["ok"], true);
    let launcher_id = added["result"]["launcher"]["launcher_id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("launcher id missing"))?
        .to_string();
    assert!(launcher_id.starts_with("manual."));
    assert_eq!(added["result"]["launcher"]["sources"], json!(["manual"]));
    assert_eq!(added["result"]["launcher"]["kind"], "exe");
    assert_eq!(added["result"]["launcher"]["name"], "demo");
    assert_eq!(added["result"]["launcher"]["open_directory"], false);

    // 重复添加同一路径被拒绝
    let duplicate = request(
        &mut host,
        3,
        &host_token,
        "launcher.add",
        json!({ "path": demo_path.to_string_lossy() }),
    )
    .await?;
    assert_eq!(duplicate["ok"], false);
    assert_eq!(duplicate["error"]["code"], "INVALID_ARGUMENT");

    // 更新名称与能力：后缀规范化并写回覆盖配置
    let updated = request(
        &mut host,
        4,
        &host_token,
        "launcher.update",
        json!({
            "launcher_id": launcher_id,
            "name": "My Demo",
            "open_directory": true,
            "open_files": ["HTML", ".md"]
        }),
    )
    .await?;
    assert_eq!(updated["ok"], true);
    assert_eq!(updated["result"]["launcher"]["name"], "My Demo");
    assert_eq!(updated["result"]["launcher"]["open_directory"], true);
    assert_eq!(
        updated["result"]["launcher"]["open_files"],
        json!([".html", ".md"])
    );
    let saved: Value = serde_json::from_str(&fs::read_to_string(
        env.root.join("global").join("launchers.json"),
    )?)?;
    assert_eq!(saved["custom"][0]["launcher_id"], launcher_id);
    assert_eq!(saved["custom"][0]["name"], "My Demo");
    assert!(saved.get("overrides").is_none());

    // 列表反映覆盖后的名称
    let listed = request(&mut host, 5, &host_token, "launcher.list", json!({})).await?;
    let names: Vec<String> = listed["result"]["launchers"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    assert!(names.iter().any(|name| name == "My Demo"));

    // 内置启动器拒绝删除
    let delete_builtin = request(
        &mut host,
        6,
        &host_token,
        "launcher.delete",
        json!({ "launcher_id": "explorer" }),
    )
    .await?;
    assert_eq!(delete_builtin["ok"], false);
    assert_eq!(delete_builtin["error"]["code"], "INVALID_ARGUMENT");

    // 删除手动添加项并从列表移除
    let deleted = request(
        &mut host,
        7,
        &host_token,
        "launcher.delete",
        json!({ "launcher_id": launcher_id }),
    )
    .await?;
    assert_eq!(deleted["ok"], true);
    assert_eq!(deleted["result"]["removed"], true);
    let after = request(&mut host, 8, &host_token, "launcher.list", json!({})).await?;
    assert_eq!(
        after["result"]["launchers"]
            .as_array()
            .map(|items| items.len()),
        Some(2)
    );

    // 工作区打开方式接受任意非空启动器标识，空列表被拒绝
    let open_with = request(
        &mut host,
        9,
        &host_token,
        "workspace.update",
        json!({ "workspace_id": "w-00", "open_with": ["explorer", "manual.custom"] }),
    )
    .await?;
    assert_eq!(open_with["ok"], true);
    assert_eq!(
        open_with["result"]["workspace"]["preferences"]["open_with"],
        json!(["explorer", "manual.custom"])
    );
    let empty_open_with = request(
        &mut host,
        10,
        &host_token,
        "workspace.update",
        json!({ "workspace_id": "w-00", "open_with": ["  "] }),
    )
    .await?;
    assert_eq!(empty_open_with["ok"], false);
    assert_eq!(empty_open_with["error"]["code"], "INVALID_ARGUMENT");
    Ok(())
}

// 覆盖：文件打开规则保存、HTML 预览类型、关闭预览回退与独立窗口请求。
#[tokio::test]
async fn workspace_file_open_rules_preview_and_window() -> anyhow::Result<()> {
    let env = TempEnv::create("file-open-rules")?;
    env.disable_startup_plugins()?;
    fs::write(
        env.workspace.join("page.html"),
        "<h1>demo</h1><script>window.x=1</script>",
    )?;
    fs::write(env.workspace.join("notes.pdf"), [0xffu8, 0xfe])?;
    fs::write(env.workspace.join("readme.txt"), "plain text")?;
    let (server, mut rx) = env.start_with_windows(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    // HTML 预览返回原始文本，由前端沙箱 iframe 禁用脚本渲染
    let html = request(
        &mut host,
        1,
        &host_token,
        "workspace.files.read",
        json!({ "workspace_id": "w-00", "path": "page.html" }),
    )
    .await?;
    assert_eq!(html["ok"], true);
    assert_eq!(html["result"]["kind"], "html");
    assert!(
        html["result"]["content"]
            .as_str()
            .map(|text| text.contains("<h1>demo</h1>"))
            .unwrap_or(false)
    );
    assert_eq!(html["result"]["openers"], json!([]));

    // 二进制文件默认不可预览
    let binary = request(
        &mut host,
        2,
        &host_token,
        "workspace.files.read",
        json!({ "workspace_id": "w-00", "path": "notes.pdf" }),
    )
    .await?;
    assert_eq!(binary["result"]["kind"], "unsupported");

    // 保存文件打开规则：固定预览后缀保留在最前，通用打开方式与自定义后缀生效
    let saved = request(
        &mut host,
        3,
        &host_token,
        "workspace.update",
        json!({
            "workspace_id": "w-00",
            "file_open": {
                "default_launchers": ["explorer"],
                "rules": [
                    { "extension": "PDF", "preview": false, "launchers": ["terminal"] },
                    { "extension": ".txt", "preview": false, "launchers": [] }
                ]
            }
        }),
    )
    .await?;
    assert_eq!(saved["ok"], true);
    let file_open = &saved["result"]["workspace"]["preferences"]["file_open"];
    assert_eq!(file_open["default_launchers"], json!(["explorer"]));
    let rules = file_open["rules"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("file_open rules missing"))?;
    assert_eq!(rules.len(), 67);
    assert_eq!(rules[0]["extension"], ".html");
    assert_eq!(rules[0]["fixed"], true);
    assert_eq!(rules[0]["preview"], true);
    assert_eq!(rules[1]["extension"], ".htm");
    let pdf_rule = rules
        .iter()
        .find(|rule| rule["extension"] == ".pdf")
        .ok_or_else(|| anyhow::anyhow!("pdf rule missing"))?;
    assert_eq!(pdf_rule["fixed"], false);
    assert_eq!(pdf_rule["launchers"], json!(["terminal"]));
    let txt_rule = rules
        .iter()
        .find(|rule| rule["extension"] == ".txt")
        .ok_or_else(|| anyhow::anyhow!("txt rule missing"))?;
    assert_eq!(txt_rule["fixed"], true);
    assert_eq!(txt_rule["preview"], true);

    // 已配置打开方式的二进制文件返回占位并携带合并后的启动器标识；文本文件默认预览
    let pdf = request(
        &mut host,
        4,
        &host_token,
        "workspace.files.read",
        json!({ "workspace_id": "w-00", "path": "notes.pdf" }),
    )
    .await?;
    assert_eq!(pdf["result"]["kind"], "unsupported");
    assert_eq!(pdf["result"]["openers"], json!(["explorer", "terminal"]));
    let text = request(
        &mut host,
        5,
        &host_token,
        "workspace.files.read",
        json!({ "workspace_id": "w-00", "path": "readme.txt" }),
    )
    .await?;
    assert_eq!(text["result"]["kind"], "text");
    assert_eq!(text["result"]["openers"], json!(["explorer"]));

    // 系统默认打开在测试环境静默成功；不存在的启动器返回 NOT_FOUND
    let system = request(
        &mut host,
        6,
        &host_token,
        "workspace.files.open_with",
        json!({ "workspace_id": "w-00", "path": "notes.pdf" }),
    )
    .await?;
    assert_eq!(system["ok"], true);
    let missing = request(
        &mut host,
        7,
        &host_token,
        "workspace.files.open_with",
        json!({ "workspace_id": "w-00", "path": "notes.pdf", "launcher_id": "manual.missing" }),
    )
    .await?;
    assert_eq!(missing["ok"], false);
    assert_eq!(missing["error"]["code"], "NOT_FOUND");

    // 目录与文件都可在资源管理器中显示，目录也可直接用系统默认方式打开
    fs::create_dir(env.workspace.join("docs"))?;
    let reveal_file = request(
        &mut host,
        9,
        &host_token,
        "workspace.files.reveal",
        json!({ "workspace_id": "w-00", "path": "notes.pdf" }),
    )
    .await?;
    assert_eq!(reveal_file["ok"], true);
    let reveal_dir = request(
        &mut host,
        10,
        &host_token,
        "workspace.files.reveal",
        json!({ "workspace_id": "w-00", "path": "docs" }),
    )
    .await?;
    assert_eq!(reveal_dir["ok"], true);
    let open_dir = request(
        &mut host,
        11,
        &host_token,
        "workspace.files.open_with",
        json!({ "workspace_id": "w-00", "path": "docs" }),
    )
    .await?;
    assert_eq!(open_dir["ok"], true);

    // 独立窗口打开会向窗口层发送文件预览请求
    let opened = request(
        &mut host,
        8,
        &host_token,
        "workspace.files.open_window",
        json!({ "workspace_id": "w-00", "path": "page.html" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    let request_item = recv_window_request(&mut rx).await?;
    match request_item {
        WindowRequest::OpenFilePreview {
            workspace_id,
            path,
            title,
        } => {
            assert_eq!(workspace_id.as_str(), "w-00");
            assert_eq!(path, "page.html");
            assert_eq!(title, "page.html");
        }
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    }
    Ok(())
}
