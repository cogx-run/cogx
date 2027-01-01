// 批次 10 挂载源与自动重载集成测试：原路径加载、不合规忽略、自动重载刷新且不写挂载目录。

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::Context;
use cogx_core::contract::FrameKind;
use common::TempEnv;
use common::connect_ws;
use common::extract_bootstrap;
use common::http_request;
use common::read_system_logs;
use common::recv_wire;
use common::request;
use serde_json::json;

// 递归收集目录下全部普通文件的相对路径与内容，用于断言 CogX 没有写入挂载目录。
fn snapshot_directory(root: &Path) -> anyhow::Result<BTreeMap<String, Vec<u8>>> {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut pending: Vec<std::path::PathBuf> = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                pending.push(entry.path());
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let relative = entry
                .path()
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            files.insert(relative, fs::read(entry.path())?);
        }
    }
    Ok(files)
}

// 访问挂载源插件首页并提取引导数据里的令牌。
async fn fetch_mount_plugin_token(port: u16, host: &str) -> anyhow::Result<String> {
    let page = http_request(port, "GET", Some(host), "/", &[]).await?;
    if page.status != 200 {
        return Err(anyhow::anyhow!("plugin page status {}", page.status));
    }
    let bootstrap = extract_bootstrap(&page.body_text()?)?;
    bootstrap["token"]
        .as_str()
        .map(|value| value.to_string())
        .context("plugin token missing")
}

// 写入一个含 index.html 的挂载插件目录。
fn write_mount_plugin(
    mount_dir: &Path,
    name: &str,
    title: &str,
    assets: &[(&str, &str)],
) -> anyhow::Result<()> {
    let directory = mount_dir.join(name);
    fs::create_dir_all(&directory)?;
    let html = format!(
        "<!DOCTYPE html><html><head><title>{title}</title><script id=\"cogx-meta\" type=\"application/json\">{}</script></head><body><h1>{title}</h1></body></html>",
        serde_json::json!({ "title": title, "version": "2.0.0", "description": "mounted plugin" })
    );
    fs::write(directory.join("index.html"), html)?;
    for (relative, content) in assets {
        let path = directory.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, content)?;
    }
    Ok(())
}

// 覆盖：挂载源登记扫描、原路径加载、添加到工作区并启用、重扫与移除；目录内只允许写入来源清单。
#[tokio::test]
async fn mount_source_register_loads_original_path_and_only_writes_manifest() -> anyhow::Result<()>
{
    let env = TempEnv::create("mount-source-api")?;
    let mount_dir = env.root.join("mount-dev");
    write_mount_plugin(
        &mount_dir,
        "alpha",
        "Mounted Alpha",
        &[("assets/style.css", "body{color:red}")],
    )?;
    // 不合规目录名与无入口目录：扫描时忽略，文件保持原样
    write_mount_plugin(&mount_dir, "Bad_Name", "Bad", &[])?;
    fs::create_dir_all(mount_dir.join("plain"))?;
    fs::write(mount_dir.join("plain/readme.txt"), b"keep")?;
    let canonical_mount = fs::canonicalize(&mount_dir)?;
    let initial_snapshot = snapshot_directory(&mount_dir)?;

    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let empty = request(&mut host, 1, &host_token, "source.list", json!({})).await?;
    assert_eq!(empty["ok"], true);
    assert_eq!(empty["data"]["items"], json!([]));

    let registered = request(
        &mut host,
        2,
        &host_token,
        "source.register",
        json!({ "path": canonical_mount.to_string_lossy() }),
    )
    .await?;
    assert_eq!(registered["ok"], true);
    let source = &registered["data"];
    let source_id = source["source_id"]
        .as_str()
        .context("source id")?
        .to_string();
    assert!(source_id.starts_with("mount-"));
    assert_eq!(source_id.len(), 38);
    assert_eq!(source["title"], "mount-dev");
    assert_eq!(source["available"], true);
    assert_eq!(source["plugins"].as_array().context("plugins")?.len(), 1);
    assert!(source["themes"].is_array());
    assert!(source["uis"].is_array());
    assert_eq!(source["plugins"][0]["plugin_name"], "alpha");
    assert_eq!(source["plugins"][0]["title"], "Mounted Alpha");
    let manifest_path = mount_dir.join(".cogx-source.json");
    assert!(manifest_path.is_file());
    let manifest_json: serde_json::Value = serde_json::from_slice(&fs::read(&manifest_path)?)?;
    assert_eq!(manifest_json["id"], source_id);
    let mut expected_snapshot = initial_snapshot.clone();
    expected_snapshot.insert(".cogx-source.json".to_string(), fs::read(&manifest_path)?);
    assert_eq!(snapshot_directory(&mount_dir)?, expected_snapshot);

    // 工作区插件列表出现未添加到工作区的挂载插件，不合规目录不出现
    let plugin_id = format!("{source_id}.alpha");
    let list = request(
        &mut host,
        3,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let plugins = list["data"]["items"].as_array().context("plugin list")?;
    let alpha = plugins
        .iter()
        .find(|item| item["plugin_id"] == plugin_id)
        .context("mounted plugin missing from workspace list")?;
    assert_eq!(alpha["installed"], true);
    assert!(alpha["record"].is_null());
    assert_eq!(alpha["source"], source_id);
    assert!(
        !plugins
            .iter()
            .any(|item| item["plugin_id"] == format!("{source_id}.bad-name"))
    );

    // 添加到工作区并启用后打开，实例按挂载来源登记
    let added = request(
        &mut host,
        4,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "added": true }),
    )
    .await?;
    assert_eq!(added["ok"], true);
    assert_eq!(added["data"]["record"]["added"], true);
    let enabled = request(
        &mut host,
        5,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "enabled": true }),
    )
    .await?;
    assert_eq!(enabled["data"]["record"]["enabled"], true);
    let opened = request(
        &mut host,
        6,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    assert!(opened["data"].is_object());

    let auto_reload = request(
        &mut host,
        7,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "auto_reload": true }),
    )
    .await?;
    assert_eq!(auto_reload["ok"], true);
    assert_eq!(auto_reload["data"]["record"]["auto_reload"], true);

    // 原路径加载：插件页与静态资源都能从挂载目录读取
    let plugin_host = format!("alpha.{source_id}.w-00.localhost:{port}");
    let page = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(page.status, 200);
    let page_text = page.body_text()?;
    assert!(page_text.contains("Mounted Alpha"));
    let _token = fetch_mount_plugin_token(port, &plugin_host).await?;
    let asset = http_request(port, "GET", Some(&plugin_host), "/assets/style.css", &[]).await?;
    assert_eq!(asset.status, 200);
    assert_eq!(asset.body_text()?, "body{color:red}");
    assert_eq!(snapshot_directory(&mount_dir)?, expected_snapshot);

    // 挂载目录新增插件后重新扫描可见
    write_mount_plugin(&mount_dir, "beta", "Mounted Beta", &[])?;
    let with_beta_snapshot = snapshot_directory(&mount_dir)?;
    let rescanned = request(
        &mut host,
        8,
        &host_token,
        "source.scan",
        json!({ "source_id": source_id }),
    )
    .await?;
    assert_eq!(rescanned["ok"], true);
    assert_eq!(
        rescanned["data"]["plugins"]
            .as_array()
            .context("plugins")?
            .len(),
        2
    );
    let list_after = request(
        &mut host,
        9,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let plugins_after = list_after["data"]["items"]
        .as_array()
        .context("plugin list after rescan")?;
    assert!(
        plugins_after
            .iter()
            .any(|item| item["plugin_id"] == format!("{source_id}.beta")
                && item["installed"] == true)
    );
    assert_eq!(snapshot_directory(&mount_dir)?, with_beta_snapshot);

    // 修改挂载源名称：持久化 title 并支持按名称搜索
    let renamed = request(
        &mut host,
        30,
        &host_token,
        "source.rename",
        json!({ "source_id": source_id, "title": "我的挂载源" }),
    )
    .await?;
    assert_eq!(renamed["ok"], true);
    assert_eq!(renamed["data"]["title"], "我的挂载源");
    let searched = request(
        &mut host,
        31,
        &host_token,
        "source.list",
        json!({ "search": "我的挂载源" }),
    )
    .await?;
    assert_eq!(searched["data"]["items"].as_array().map(Vec::len), Some(1));

    // 移除挂载源：添加记录与偏好保留，归入「已添加但无源码」分类；挂载目录文件不动
    let removed = request(
        &mut host,
        10,
        &host_token,
        "source.remove",
        json!({ "source_id": source_id }),
    )
    .await?;
    assert_eq!(removed["ok"], true);
    assert_eq!(removed["data"]["removed"], true);
    let raw_entries = fs::read_to_string(env.workspace.join(".cogx").join("plugins.json"))?;
    let entries: Vec<serde_json::Value> = serde_json::from_str(&raw_entries)?;
    let alpha_entry = entries
        .iter()
        .find(|item| item["source"] == source_id.as_str() && item["plugin_name"] == "alpha")
        .context("removed source plugin record should be kept with preferences")?;
    assert_eq!(alpha_entry["added"], true);
    assert_eq!(alpha_entry["enabled"], true);
    assert_eq!(alpha_entry["auto_reload"], true);
    let list_removed = request(&mut host, 11, &host_token, "source.list", json!({})).await?;
    assert_eq!(list_removed["data"]["items"], json!([]));
    let list_after_remove = request(
        &mut host,
        12,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let remaining = list_after_remove["data"]["items"]
        .as_array()
        .context("plugin list after remove")?;
    let alpha_after = remaining
        .iter()
        .find(|item| item["plugin_id"] == plugin_id)
        .context("removed source plugin should stay in missing category")?;
    assert_eq!(alpha_after["installed"], false);
    assert_eq!(alpha_after["record"]["added"], true);
    assert_eq!(list_after_remove["data"]["category_counts"]["added"], 0);
    assert_eq!(list_after_remove["data"]["category_counts"]["missing"], 1);
    assert_eq!(snapshot_directory(&mount_dir)?, with_beta_snapshot);

    // 重新登记同一挂载目录后，原添加记录自动回到已添加状态，无需再次添加
    let re_registered = request(
        &mut host,
        13,
        &host_token,
        "source.register",
        json!({ "path": canonical_mount.to_string_lossy() }),
    )
    .await?;
    assert_eq!(re_registered["ok"], true);
    let list_after_re_register = request(
        &mut host,
        14,
        &host_token,
        "plugin.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    let re_added = list_after_re_register["data"]["items"]
        .as_array()
        .context("plugin list after re-register")?
        .iter()
        .find(|item| item["plugin_id"] == plugin_id)
        .context("re-registered plugin missing")?;
    assert_eq!(re_added["installed"], true);
    assert_eq!(re_added["record"]["added"], true);
    assert_eq!(
        list_after_re_register["data"]["category_counts"]["added"],
        1
    );
    assert_eq!(
        list_after_re_register["data"]["category_counts"]["missing"],
        0
    );
    Ok(())
}

// 覆盖：开启自动重载后文件保存触发 _cogx_reload、资源 no-store；关闭后不再推送。
#[tokio::test]
async fn auto_reload_pushes_reload_on_save_and_switches_no_store() -> anyhow::Result<()> {
    let env = TempEnv::create("auto-reload")?;
    let mount_dir = env.root.join("mount-hot");
    write_mount_plugin(&mount_dir, "hot", "Hot Plugin", &[("data.txt", "v1")])?;
    let canonical_mount = fs::canonicalize(&mount_dir)?;

    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;
    let registered = request(
        &mut host,
        1,
        &host_token,
        "source.register",
        json!({ "path": canonical_mount.to_string_lossy() }),
    )
    .await?;
    let source_id = registered["data"]["source_id"]
        .as_str()
        .context("source id")?
        .to_string();
    let plugin_id = format!("{source_id}.hot");
    request(
        &mut host,
        2,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "added": true }),
    )
    .await?;
    request(
        &mut host,
        3,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "enabled": true }),
    )
    .await?;
    request(
        &mut host,
        4,
        &host_token,
        "plugin.run",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id }),
    )
    .await?;

    let plugin_host = format!("hot.{source_id}.w-00.localhost:{port}");
    let plugin_token = fetch_mount_plugin_token(port, &plugin_host).await?;
    let mut plugin = connect_ws(port, &host_host).await?;
    // 订阅一个普通事件，顺带把插件连接挂到实例上
    let attached = request(
        &mut plugin,
        1,
        &plugin_token,
        "events.on",
        json!({ "id": 1, "callback_id": 1, "events": ["ping"] }),
    )
    .await?;
    assert_eq!(attached["ok"], true);

    let before_snapshot = snapshot_directory(&mount_dir)?;
    let auto_reload = request(
        &mut host,
        5,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "auto_reload": true }),
    )
    .await?;
    assert_eq!(auto_reload["ok"], true);

    // 自动重载开启期间资源 no-store
    let first_asset = http_request(port, "GET", Some(&plugin_host), "/data.txt", &[]).await?;
    assert_eq!(first_asset.status, 200);
    assert_eq!(first_asset.body_text()?, "v1");
    assert_eq!(first_asset.header("cache-control"), Some("no-store"));

    // 等轮询记录基线后修改文件，应收到内部 reload 推送
    tokio::time::sleep(Duration::from_millis(500)).await;
    fs::write(mount_dir.join("hot").join("data.txt"), "v2")?;
    let (kind, frame, _payload) = recv_wire(&mut plugin).await?;
    assert_eq!(kind, FrameKind::Push);
    assert_eq!(frame["event"], "_cogx_reload");
    // 只增改数据文件内容，不产生额外文件
    let after_snapshot = snapshot_directory(&mount_dir)?;
    assert_eq!(
        after_snapshot.keys().cloned().collect::<Vec<_>>(),
        before_snapshot.keys().cloned().collect::<Vec<_>>()
    );
    assert_eq!(
        fs::read(mount_dir.join("hot").join("data.txt"))?,
        b"v2".to_vec()
    );
    let refreshed = http_request(port, "GET", Some(&plugin_host), "/data.txt", &[]).await?;
    assert_eq!(refreshed.body_text()?, "v2");
    assert_eq!(refreshed.header("cache-control"), Some("no-store"));
    let logs = read_system_logs(&env.logs)?;
    assert!(logs.iter().any(|record| {
        record["event"] == "plugin.reload"
            && record["result"] == "RELOADED"
            && record["plugin_id"] == plugin_id
    }));

    // 关闭自动重载后修改文件不再推送
    request(
        &mut host,
        6,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": plugin_id, "auto_reload": false }),
    )
    .await?;
    tokio::time::sleep(Duration::from_millis(300)).await;
    fs::write(mount_dir.join("hot").join("data.txt"), "v3")?;
    let quiet = tokio::time::timeout(Duration::from_millis(700), recv_wire(&mut plugin)).await;
    assert!(quiet.is_err(), "auto reload should stop after disabled");
    Ok(())
}
