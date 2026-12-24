use super::super::TokenIdentity;
use super::super::TokenTable;
use super::plugin_identity;
use crate::address::solo_window_label;
use crate::address::weblet_window_label;
use crate::contract::AuthRecord;
use crate::contract::PageConnectionId;
use crate::contract::PluginConfig;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;

// 覆盖：令牌表维护页面连接去重/摘除，并按工作区过滤运行中的插件标识。
#[test]
fn token_table_tracks_connections_and_workspace_plugins() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let workspace_a = WorkspaceId::parse("w-00")?;
    let workspace_b = WorkspaceId::parse("w-01")?;
    let pet = plugin_identity(
        workspace_a.clone(),
        PluginName::parse("pet")?,
        PluginMode::Dock,
        "workspace-w-00",
    )?;
    let clock = plugin_identity(
        workspace_a.clone(),
        PluginName::parse("clock")?,
        PluginMode::Dock,
        "workspace-w-00",
    )?;
    let other = plugin_identity(
        workspace_b.clone(),
        PluginName::parse("pet")?,
        PluginMode::Dock,
        "workspace-w-01",
    )?;
    table.issue(clock)?;
    table.issue(pet)?;
    table.issue(other)?;

    let first = PageConnectionId(1);
    let second = PageConnectionId(2);
    assert!(table.add_connection("pet.local.w-00.localhost", first));
    assert!(table.add_connection("pet.local.w-00.localhost", first));
    assert!(table.add_connection("pet.local.w-00.localhost", second));
    let connections = table
        .lookup_by_domain("pet.local.w-00.localhost")
        .map(|item| item.page_connections().to_vec());
    assert_eq!(connections, Some(vec![first, second]));
    assert_eq!(
        table
            .lookup_by_connection(first)
            .and_then(|entry| entry.plugin_id()),
        Some(PluginId::parse("local.pet")?)
    );

    table.detach_connection(first);
    let connections = table
        .lookup_by_domain("pet.local.w-00.localhost")
        .map(|item| item.page_connections().to_vec());
    assert_eq!(connections, Some(vec![second]));

    let ids = table.running_plugin_ids(&workspace_a);
    assert_eq!(
        ids,
        vec![
            PluginId::parse("local.clock")?,
            PluginId::parse("local.pet")?
        ]
    );
    assert_eq!(table.plugin_instances().len(), 3);
    assert_eq!(table.all_entries().len(), 3);
    assert_eq!(table.len(), 3);
    Ok(())
}

// 覆盖：按工作区与插件标识定位令牌并同步授权快照；未运行插件更新返回 false。
#[test]
fn token_table_locates_plugin_and_updates_auth_snapshot() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.my-tool")?;
    let plugin_name = PluginName::parse("my-tool")?;
    let identity = plugin_identity(
        workspace_id.clone(),
        plugin_name,
        PluginMode::Solo,
        "solo-w-00-my-tool",
    )?;
    let token = table.issue(identity)?;
    let (found_token, _) = table
        .find_plugin(&workspace_id, &plugin_id)
        .ok_or_else(|| anyhow::anyhow!("plugin token missing"))?;
    assert_eq!(found_token, token);

    let next = AuthRecord {
        quota_mb: 2048,
        ..AuthRecord::default()
    };
    assert!(table.update_auth(&workspace_id, &plugin_id, next));
    assert_eq!(
        table
            .lookup(&token)
            .and_then(|entry| entry.auth().cloned())
            .map(|auth| auth.quota_mb),
        Some(2048)
    );
    let missing = PluginId::parse("local.ghost")?;
    assert!(!table.update_auth(&workspace_id, &missing, AuthRecord::default()));
    Ok(())
}

// 覆盖：Solo/Weblet 插件窗口标签单独建索引，同名不同来源标签不冲突，移除与更新同步清理。
#[test]
fn token_table_indexes_plugin_window_labels_by_source() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("site")?;
    let mounted_source = SourceId::parse("mount-0123456789abcdef0123456789abcdef")?;
    let local_plugin_id = PluginId::from_parts(&SourceId::local(), &plugin_name);
    let mounted_plugin_id = PluginId::from_parts(&mounted_source, &plugin_name);
    let local_label = weblet_window_label(&workspace_id, &local_plugin_id);
    let mounted_label = weblet_window_label(&workspace_id, &mounted_plugin_id);
    assert_ne!(local_label, mounted_label);

    let local_identity = TokenIdentity::plugin(
        workspace_id.clone(),
        SourceId::local(),
        plugin_name.clone(),
        PluginMode::Solo,
        local_label.clone(),
        1765584000123,
        AuthRecord::default(),
    );
    let local_token = table.issue(local_identity)?;
    let mounted_identity = TokenIdentity::plugin(
        workspace_id.clone(),
        mounted_source,
        plugin_name.clone(),
        PluginMode::Solo,
        mounted_label.clone(),
        1765584000124,
        AuthRecord::default(),
    );
    let mounted_token = table.issue(mounted_identity)?;

    // 两个同名不同来源的 Weblet 按标签各查各的条目
    let found_local = table.lookup_plugin_by_label(&local_label);
    assert_eq!(
        found_local.as_ref().map(|(token, _)| token),
        Some(&local_token)
    );
    assert_eq!(
        found_local.and_then(|(_, entry)| entry.plugin_id()),
        Some(PluginId::parse("local.site")?)
    );
    let found_mounted = table.lookup_plugin_by_label(&mounted_label);
    assert_eq!(
        found_mounted.as_ref().map(|(token, _)| token),
        Some(&mounted_token)
    );
    assert_eq!(
        found_mounted.and_then(|(_, entry)| entry.plugin_id()),
        Some(mounted_plugin_id.clone())
    );
    // 宿主标签索引不收录插件窗口标签
    assert!(table.lookup_by_label(&local_label).is_none());

    // 插件窗口标签已被占用时，即使域名不同也拒绝签发
    let duplicate_label = TokenIdentity::plugin(
        workspace_id.clone(),
        SourceId::local(),
        PluginName::parse("other")?,
        PluginMode::Solo,
        local_label.clone(),
        1765584000123,
        AuthRecord::default(),
    );
    assert!(table.issue(duplicate_label).is_err());

    // Dock 插件窗口标签不进插件窗口索引
    let dock = plugin_identity(
        workspace_id.clone(),
        PluginName::parse("dock-demo")?,
        PluginMode::Dock,
        "workspace-w-00",
    )?;
    table.issue(dock)?;
    assert!(table.lookup_plugin_by_label("workspace-w-00").is_none());

    // 形态或标签变更后旧标签索引被清理，新标签可命中
    let moved_label = solo_window_label(&workspace_id, &local_plugin_id);
    let moved_identity = TokenIdentity::plugin(
        workspace_id.clone(),
        SourceId::local(),
        plugin_name,
        PluginMode::Solo,
        moved_label.clone(),
        1765584000123,
        AuthRecord::default(),
    );
    assert!(table.update_identity(&local_token, moved_identity));
    assert!(table.lookup_plugin_by_label(&local_label).is_none());
    assert_eq!(
        table
            .lookup_plugin_by_label(&moved_label)
            .map(|(token, _)| token),
        Some(local_token.clone())
    );

    // 吊销与按域移除都会清理插件窗口标签索引
    assert!(table.revoke(&local_token));
    assert!(table.lookup_plugin_by_label(&moved_label).is_none());
    let mounted_domain = table
        .lookup(&mounted_token)
        .and_then(|entry| entry.domain())
        .ok_or_else(|| anyhow::anyhow!("mounted domain missing"))?;
    assert!(table.remove_by_domain(&mounted_domain).is_some());
    assert!(table.lookup_plugin_by_label(&mounted_label).is_none());
    Ok(())
}

// 覆盖：插件配置快照随令牌条目存取，未运行插件更新返回 false。
#[test]
fn token_table_updates_config_snapshot() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.my-tool")?;
    let identity = plugin_identity(
        workspace_id.clone(),
        PluginName::parse("my-tool")?,
        PluginMode::Solo,
        "solo-w-00-local-my-tool",
    )?;
    let token = table.issue(identity)?;
    assert_eq!(
        table
            .lookup(&token)
            .and_then(|entry| entry.config().cloned()),
        None
    );

    let mut config = PluginConfig::default();
    config
        .0
        .insert("workMinutes".to_string(), serde_json::json!(25));
    assert!(table.update_config(&workspace_id, &plugin_id, config.clone()));
    assert_eq!(
        table
            .lookup(&token)
            .and_then(|entry| entry.config().cloned()),
        Some(config)
    );

    let missing = PluginId::parse("local.ghost")?;
    assert!(!table.update_config(&workspace_id, &missing, PluginConfig::default()));
    Ok(())
}
