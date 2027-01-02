// 工坊发布视图测试：跨工作区与挂载源扫描候选、只返回 GitHub 发布源，并校验来源标题回退。

use super::create_state;
use crate::contract::BackupKind;
use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::WorkspaceId;
use crate::identity::github_source_id_for_repo;
use crate::source_manifest::SourceManifest;
use crate::test_support::create_temp_root;
use cogx_fs as fs;
use std::path::Path;

// 写入一个最小可扫描插件（index.html + #cogx-meta），可选声明图标路径。
fn write_plugin(directory: &Path, title: &str, icon: Option<&str>) -> anyhow::Result<()> {
    write_plugin_version(directory, title, "1.2.3", icon)
}

// 按指定版本写入最小可扫描插件，用于覆盖升级与备份场景。
fn write_plugin_version(
    directory: &Path,
    title: &str,
    version: &str,
    icon: Option<&str>,
) -> anyhow::Result<()> {
    fs::create_dir_all(directory)?;
    let mut meta = serde_json::json!({
        "title": title,
        "version": version,
        "description": "desc",
        "author": "mo7"
    });
    if let Some(icon) = icon {
        meta["icon"] = serde_json::Value::String(icon.to_string());
    }
    let html = format!(
        "<!DOCTYPE html><html><head><title>{title}</title><script id=\"cogx-meta\" type=\"application/json\">{meta}</script></head><body></body></html>"
    );
    fs::write(directory.join("index.html"), html)?;
    Ok(())
}

// 覆盖：publish_view 汇总全部工作区私有插件与挂载源插件，sources 只含已登记 GitHub 源。
#[test]
fn publish_view_scans_all_workspaces_and_mount_sources() -> anyhow::Result<()> {
    let root = create_temp_root("workshop-publish-view")?;
    let state = create_state(root.join("logs"))?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(&workspace_dir)?;
    let workspace =
        state.register_workspace(workspace_dir.to_string_lossy().as_ref(), Some("我的工作区"))?;
    write_plugin(
        &workspace_dir
            .join(".cogx")
            .join("plugins")
            .join("local-demo"),
        "Local Demo",
        Some("icon.png"),
    )?;
    fs::write(
        workspace_dir
            .join(".cogx")
            .join("plugins")
            .join("local-demo")
            .join("icon.png"),
        [137u8, 80, 78, 71],
    )?;

    let mount_dir = root.join("mount-source");
    write_plugin(&mount_dir.join("mount-demo"), "Mount Demo", None)?;
    let mount = state.mount_sources.register(&mount_dir, 1000)?;

    let (repo, source_id) = github_source_id_for_repo("Mo7/Plugins")?;
    let manifest = SourceManifest::new_initial("我的源", "简介", "mo7", "2027-01-01T00:00:00Z");
    let registered = state.register_github_source(&source_id, &repo, &manifest)?;
    assert_eq!(registered.title, "我的源");

    let view = state.publish_view()?;
    assert_eq!(view.sources.len(), 1);
    assert_eq!(view.sources[0].source_id, source_id);
    assert_eq!(view.sources[0].repo, "mo7/plugins");
    assert_eq!(view.sources[0].entry_count, 0);
    assert_eq!(view.candidates.len(), 2);

    let local = view
        .candidates
        .iter()
        .find(|item| item.plugin_name.as_str() == "local-demo")
        .ok_or_else(|| anyhow::anyhow!("missing local candidate"))?;
    assert_eq!(local.workspace_id.as_ref(), Some(&workspace.workspace_id));
    assert_eq!(local.source_title, "我的工作区");
    assert!(local.code_directory.ends_with("local-demo"));
    assert!(local.publishable);

    // 图标缩略图按声明的相对路径解析为 data URL；index.html 解析为可打开的绝对路径。
    let icon_url = state
        .publish_plugin_icon_data_url(Some(&workspace.workspace_id), &local.plugin_id)?
        .ok_or_else(|| anyhow::anyhow!("missing icon data url"))?;
    assert!(icon_url.starts_with("data:image/png;base64,"));
    let index_path =
        state.publish_plugin_index_file(Some(&workspace.workspace_id), &local.plugin_id)?;
    assert!(index_path.ends_with("index.html"));

    let mount_candidate = view
        .candidates
        .iter()
        .find(|item| item.plugin_name.as_str() == "mount-demo")
        .ok_or_else(|| anyhow::anyhow!("missing mount candidate"))?;
    assert!(mount_candidate.workspace_id.is_none());
    assert_eq!(mount_candidate.source_title, mount.title);
    assert!(mount_candidate.publishable);

    let github_sources = state.github_sources_view();
    assert_eq!(github_sources.len(), 1);
    assert_eq!(github_sources[0].source_id, source_id);
    assert_eq!(github_sources[0].repo, "mo7/plugins");
    assert_eq!(github_sources[0].title, "我的源");
    assert_eq!(
        github_sources[0].updated_at.as_deref(),
        Some("2027-01-01T00:00:00Z")
    );

    // 取消登记只移除本地快照，不影响工作区与挂载源候选。
    assert!(state.mount_sources().remove_github_source(&source_id)?);
    assert!(state.github_sources_view().is_empty());
    assert!(!state.mount_sources().remove_github_source(&source_id)?);
    assert_eq!(state.publish_view()?.candidates.len(), 2);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：批量生成插件包完全覆盖旧暂存、共享 Release 信息，并按最终下载地址刷新 cogx-source.json。
#[test]
fn prepare_publish_batch_and_manifest_with_final_urls() -> anyhow::Result<()> {
    let root = create_temp_root("workshop-publish-batch")?;
    let state = create_state(root.join("logs"))?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(&workspace_dir)?;
    state.register_workspace(workspace_dir.to_string_lossy().as_ref(), Some("批量工作区"))?;
    let plugins_root = workspace_dir.join(".cogx").join("plugins");
    write_plugin(&plugins_root.join("alpha"), "Alpha", None)?;
    write_plugin(&plugins_root.join("beta"), "Beta", None)?;
    let (repo, source_id) = github_source_id_for_repo("mo7/batch")?;
    let manifest = SourceManifest::new_initial("批量源", "", "", "2027-01-01T00:00:00Z");
    state.register_github_source(&source_id, &repo, &manifest)?;

    let view = state.publish_view()?;
    let mut targets: Vec<(Option<WorkspaceId>, PluginId)> = Vec::new();
    for candidate in &view.candidates {
        targets.push((candidate.workspace_id.clone(), candidate.plugin_id.clone()));
    }
    assert_eq!(targets.len(), 2);
    let remote = manifest.to_json_string()?;
    let prepared = state.prepare_publish(&source_id, &targets)?;
    assert_eq!(prepared.packages.len(), 2);
    assert!(prepared.release_tag.starts_with("release-"));
    assert!(prepared.release_title.contains("批量源"));
    let staging_dir = state.publish_staging_dir(&source_id)?;
    assert!(!staging_dir.join("cogx-source.json").exists());
    for pkg in &prepared.packages {
        assert!(Path::new(&pkg.zip_path).is_file());
        assert_eq!(
            Path::new(&pkg.zip_path).parent(),
            Some(staging_dir.as_path())
        );
        assert!(pkg.asset_url.contains(&prepared.release_tag));
    }

    // 重复生成完全覆盖：旧版本遗留文件会被清理。
    let stale = staging_dir.join("stale.txt");
    fs::write(&stale, b"old")?;
    let again = state.prepare_publish(&source_id, &targets)?;
    assert_eq!(again.packages.len(), 2);
    assert!(!stale.exists());

    let final_urls: Vec<(Option<WorkspaceId>, PluginId, String)> = again
        .packages
        .iter()
        .map(|pkg| {
            (
                pkg.workspace_id.clone(),
                pkg.plugin_id.clone(),
                format!(
                    "https://example.com/{}/{}",
                    pkg.plugin_id.as_str(),
                    pkg.asset_name
                ),
            )
        })
        .collect();
    let built = state.publish_manifest_with_urls(&source_id, &final_urls, &remote)?;
    let parsed = SourceManifest::parse(&built.source_json)?;
    assert_eq!(parsed.list.len(), 2);
    assert!(built.source_json.contains("https://example.com/"));
    assert!(!staging_dir.join("cogx-source.json").exists());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：已登记 GitHub 源的插件条目合成未安装视图；下载安装后进入工作区列表并标记为已添加启用。
#[test]
fn list_plugins_includes_github_entries_and_install_adds_to_workspace() -> anyhow::Result<()> {
    let root = create_temp_root("workshop-github-install")?;
    let state = create_state(root.join("logs"))?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(&workspace_dir)?;
    let workspace =
        state.register_workspace(workspace_dir.to_string_lossy().as_ref(), Some("安装测试"))?;
    let plugins_root = workspace_dir.join(".cogx").join("plugins");
    write_plugin(&plugins_root.join("alpha"), "Alpha", None)?;
    let (repo, source_id) = github_source_id_for_repo("mo7/install-test")?;
    let digest = "0".repeat(64);
    let raw = serde_json::json!({
        "schema_version": 1,
        "title": "安装源",
        "description": "源简介",
        "author": "mo7",
        "updated_at": "2027-01-01T00:00:00Z",
        "list": [{
            "type": "plugin",
            "id": "alpha",
            "title": "Alpha",
            "description": "远程插件",
            "version": "1.2.3",
            "url": "https://example.com/alpha.zip",
            "sha256": digest,
            "keywords": ["demo"]
        }]
    });
    let manifest = SourceManifest::parse(&raw.to_string())?;
    state.register_github_source(&source_id, &repo, &manifest)?;

    // 未安装状态：列表按来源条目元数据合成 PluginView，不产生工作区登记记录。
    let plugin_name = PluginName::parse("alpha")?;
    let plugin_id = PluginId::from_parts(&source_id, &plugin_name);
    let listed = state.list_plugins(&workspace.workspace_id)?;
    let remote = listed
        .iter()
        .find(|item| item.plugin_id == plugin_id)
        .ok_or_else(|| anyhow::anyhow!("missing github plugin entry"))?;
    assert!(!remote.installed);
    assert!(remote.record.is_none());
    assert_eq!(
        remote.meta.as_ref().map(|meta| meta.title.as_str()),
        Some("Alpha")
    );
    assert_eq!(
        remote.meta.as_ref().map(|meta| meta.keywords.clone()),
        Some(vec!["demo".to_string()])
    );

    // 由发布打包流程生成规范 zip，再模拟从仓库下载后安装到工作区。
    let local = state
        .publish_view()?
        .candidates
        .into_iter()
        .find(|item| item.plugin_name == plugin_name)
        .ok_or_else(|| anyhow::anyhow!("missing local candidate"))?;
    let targets = vec![(local.workspace_id.clone(), local.plugin_id.clone())];
    let prepared = state.prepare_publish(&source_id, &targets)?;
    let zip_bytes = fs::read(&prepared.packages[0].zip_path)?;
    let installed = state.install_github_plugin(
        &workspace.workspace_id,
        &source_id,
        &plugin_name,
        &zip_bytes,
    )?;
    assert!(installed.installed);
    assert_eq!(
        installed.record.as_ref().map(|entry| entry.added),
        Some(true)
    );
    let after = state.list_plugins(&workspace.workspace_id)?;
    let remote_after = after
        .iter()
        .find(|item| item.plugin_id == plugin_id)
        .ok_or_else(|| anyhow::anyhow!("missing installed github plugin"))?;
    assert!(remote_after.installed);
    assert_eq!(
        remote_after.record.as_ref().map(|entry| entry.enabled),
        Some(true)
    );

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：GitHub 源插件升级保留登记状态与数据、更新前生成备份、可回退旧版本、卸载后回到未安装状态。
#[test]
fn github_plugin_update_backup_restore_and_uninstall() -> anyhow::Result<()> {
    let root = create_temp_root("workshop-github-update")?;
    let state = create_state(root.join("logs"))?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(&workspace_dir)?;
    let workspace =
        state.register_workspace(workspace_dir.to_string_lossy().as_ref(), Some("升级测试"))?;
    let plugins_root = workspace_dir.join(".cogx").join("plugins").join("alpha");
    write_plugin_version(&plugins_root, "Alpha", "1.0.0", None)?;
    let (repo, source_id) = github_source_id_for_repo("mo7/update-test")?;
    let digest = "0".repeat(64);
    let raw = serde_json::json!({
        "schema_version": 1,
        "title": "升级源",
        "updated_at": "2027-01-01T00:00:00Z",
        "list": [{
            "type": "plugin",
            "id": "alpha",
            "title": "Alpha",
            "description": "远程插件",
            "version": "1.0.0",
            "url": "https://example.com/alpha-1.0.0.zip",
            "sha256": digest,
            "keywords": ["demo"]
        }]
    });
    let manifest = SourceManifest::parse(&raw.to_string())?;
    state.register_github_source(&source_id, &repo, &manifest)?;
    let plugin_name = PluginName::parse("alpha")?;
    let plugin_id = PluginId::from_parts(&source_id, &plugin_name);

    // 安装 1.0.0 并写入一条数据，验证后续升级与卸载都不动数据。
    let local = state
        .publish_view()?
        .candidates
        .into_iter()
        .find(|item| item.plugin_name == plugin_name)
        .ok_or_else(|| anyhow::anyhow!("missing local candidate"))?;
    let targets = vec![(local.workspace_id.clone(), local.plugin_id.clone())];
    let prepared = state.prepare_publish(&source_id, &targets)?;
    let bytes_100 = fs::read(&prepared.packages[0].zip_path)?;
    let installed = state.install_github_plugin(
        &workspace.workspace_id,
        &source_id,
        &plugin_name,
        &bytes_100,
    )?;
    assert_eq!(
        installed.meta.as_ref().map(|meta| meta.version.as_str()),
        Some("1.0.0")
    );
    let storage_marker = workspace_dir
        .join(".cogx")
        .join("storage")
        .join(plugin_id.as_str())
        .join("marker.txt");
    fs::create_dir_all(
        storage_marker
            .parent()
            .ok_or_else(|| anyhow::anyhow!("no parent"))?,
    )?;
    fs::write(&storage_marker, b"keep")?;

    // 本地插件升到 1.1.0 后重新打包，走同一安装入口完成更新。
    write_plugin_version(&plugins_root, "Alpha", "1.1.0", None)?;
    let prepared_update = state.prepare_publish(&source_id, &targets)?;
    let bytes_110 = fs::read(&prepared_update.packages[0].zip_path)?;
    let updated = state.install_github_plugin(
        &workspace.workspace_id,
        &source_id,
        &plugin_name,
        &bytes_110,
    )?;
    assert_eq!(
        updated.meta.as_ref().map(|meta| meta.version.as_str()),
        Some("1.1.0")
    );
    assert_eq!(updated.record.as_ref().map(|entry| entry.added), Some(true));
    assert_eq!(
        updated.record.as_ref().map(|entry| entry.enabled),
        Some(true)
    );
    assert!(storage_marker.is_file());

    // 不允许用旧版本直接覆盖新版本；旧代码已进入工作区备份并可回退。
    assert!(
        state
            .install_github_plugin(
                &workspace.workspace_id,
                &source_id,
                &plugin_name,
                &bytes_100,
            )
            .is_err()
    );
    let backups = state.list_backups(
        Some(&workspace.workspace_id),
        Some(BackupKind::Plugin),
        Some(plugin_id.as_str()),
    )?;
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].version, "1.0.0");
    state.restore_backup(
        BackupKind::Plugin,
        Some(&workspace.workspace_id),
        plugin_id.as_str(),
        &backups[0].name,
    )?;
    let restored = state.plugin_view(&workspace.workspace_id, &plugin_id)?;
    assert_eq!(
        restored.meta.as_ref().map(|meta| meta.version.as_str()),
        Some("1.0.0")
    );

    // 卸载后源码目录与登记记录移除，插件回到未安装状态，数据保留。
    assert!(state.uninstall_github_plugin(&workspace.workspace_id, &source_id, &plugin_name)?);
    let listed = state.list_plugins(&workspace.workspace_id)?;
    let after = listed
        .iter()
        .find(|item| item.plugin_id == plugin_id)
        .ok_or_else(|| anyhow::anyhow!("missing uninstalled github plugin"))?;
    assert!(!after.installed);
    assert!(after.record.is_none());
    assert!(storage_marker.is_file());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：远程清单标题为空时不覆盖已登记名称；首次登记空标题回退仓库名。
#[test]
fn register_github_source_falls_back_and_preserves_title() -> anyhow::Result<()> {
    let root = create_temp_root("workshop-github-title")?;
    let state = create_state(root.join("logs"))?;
    let (repo, source_id) = github_source_id_for_repo("mo7/plugins")?;

    let empty = SourceManifest::new_initial("", "", "", "2027-01-01T00:00:00Z");
    let first = state.register_github_source(&source_id, &repo, &empty)?;
    assert_eq!(first.title, repo);

    let named = SourceManifest::new_initial("我的源", "", "", "2027-01-02T00:00:00Z");
    let renamed = state.register_github_source(&source_id, &repo, &named)?;
    assert_eq!(renamed.title, "我的源");

    let refreshed = state.register_github_source(&source_id, &repo, &empty)?;
    assert_eq!(refreshed.title, "我的源");

    let _ = fs::remove_dir_all(&root);
    Ok(())
}
