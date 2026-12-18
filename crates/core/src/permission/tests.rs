// 权限与授权表单元测试：覆盖加载容错、授予/撤回落盘、目录范围判定、软链越界与配额。

use std::fs;
use std::path::Path;
use std::path::PathBuf;

use super::PermissionService;
use super::WorkspaceAccess;
use super::quota_mb_to_bytes;
use crate::contract::AuthRecord;
use crate::contract::PluginId;
use crate::contract::WorkspaceGrants;
use crate::test_support::create_temp_root;

// 准备工作区根与 `.cogx/auth` 目录，返回（临时根, 工作区根）。
fn create_workspace(tag: &str) -> anyhow::Result<(PathBuf, PathBuf)> {
    let root = create_temp_root(tag)?;
    let workspace = root.join("workspace");
    fs::create_dir_all(workspace.join(".cogx").join("auth"))?;
    Ok((root, workspace))
}

// 在工作区里写入指定相对路径的文件（自动建父目录）。
fn write_file(workspace: &Path, relative: &str, content: &[u8]) -> anyhow::Result<()> {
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

// 覆盖：空工作区默认未授权且配额 1024 MB；全部记录为空。
#[test]
fn defaults_to_unauthorized_with_default_quota() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-default")?;
    let service = PermissionService::load(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;
    let record = service.record(&plugin_id);
    assert_eq!(record, AuthRecord::default());
    assert!(record.network.is_empty());
    assert!(record.workspace.read.is_empty());
    assert!(record.workspace.write.is_empty());
    assert_eq!(record.quota_mb, 1024);
    assert!(service.load_warning().is_none());
    assert!(service.all_records().is_empty());
    assert!(!service.can_network(&plugin_id, "api.github.com"));
    assert_eq!(quota_mb_to_bytes(2), 2 * 1024 * 1024);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：加载有效/损坏/部分非法记录；非法文件名跳过，损坏记录回落默认值并给警告。
#[test]
fn loads_valid_corrupted_and_invalid_auth_files() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-load")?;
    let auth = workspace.join(".cogx").join("auth");
    fs::write(
        auth.join("local.alpha.json"),
        r#"{"network":["API.GitHub.com"],"workspace":{"read":["notes/"],"write":[]},"quota_mb":512}"#,
    )?;
    fs::write(auth.join("local.beta.json"), "{broken")?;
    fs::write(
        auth.join("local.gamma.json"),
        r#"{"network":["bad host","api.example.com","api.example.com"],"workspace":{"read":["../escape","notes","notes"],"write":["."]},"quota_mb":0}"#,
    )?;
    fs::write(auth.join("invalid-name.json"), "{}")?;
    fs::write(auth.join("notes.txt"), "ignored")?;

    let service = PermissionService::load(&workspace);
    assert!(service.load_warning().is_some());

    let alpha = service.record(&PluginId::parse("local.alpha")?);
    assert_eq!(alpha.network, vec!["api.github.com".to_string()]);
    assert_eq!(alpha.workspace.read, vec!["notes".to_string()]);
    assert_eq!(alpha.quota_mb, 512);

    let beta = service.record(&PluginId::parse("local.beta")?);
    assert_eq!(beta, AuthRecord::default());

    let gamma = service.record(&PluginId::parse("local.gamma")?);
    assert_eq!(gamma.network, vec!["api.example.com".to_string()]);
    assert_eq!(gamma.workspace.read, vec!["notes".to_string()]);
    // "." 归一化为根授权（空串）；0 配额回落默认 1024
    assert_eq!(gamma.workspace.write, vec![String::new()]);
    assert_eq!(gamma.quota_mb, 1024);
    assert_eq!(service.all_records().len(), 3);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：网络主机授予/撤回大小写归一、重复幂等、落盘后可重新加载，非法主机被拒。
#[test]
fn grants_and_revokes_network_hosts_with_persistence() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-network")?;
    let service = PermissionService::load(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;
    let record = service.set_network(&plugin_id, "  API.GitHub.com ", true)?;
    assert_eq!(record.network, vec!["api.github.com".to_string()]);
    assert!(service.can_network(&plugin_id, "api.github.com"));
    assert!(service.can_network(&plugin_id, "API.GITHUB.COM"));
    // 重复授予不产生重复项
    let record = service.set_network(&plugin_id, "api.github.com", true)?;
    assert_eq!(record.network.len(), 1);
    let auth_path = workspace.join(".cogx").join("auth").join("local.demo.json");
    let saved: AuthRecord = serde_json::from_str(&fs::read_to_string(&auth_path)?)?;
    assert_eq!(saved.network, vec!["api.github.com".to_string()]);

    let record = service.set_network(&plugin_id, "api.github.com", false)?;
    assert!(record.network.is_empty());
    assert!(!service.can_network(&plugin_id, "api.github.com"));
    for bad in ["", "bad host", "https://a.com", "a/b", "a:b"] {
        assert!(service.set_network(&plugin_id, bad, true).is_err());
    }
    let reloaded = PermissionService::load(&workspace);
    assert!(reloaded.record(&plugin_id).network.is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：read/write 目录授权互相独立，目录规整与非法目录拒绝，落盘字段正确。
#[test]
fn grants_workspace_directories_independently() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-workspace")?;
    let service = PermissionService::load(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;
    let record = service.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, "notes/", true)?;
    assert_eq!(record.workspace.read, vec!["notes".to_string()]);
    assert!(record.workspace.write.is_empty());
    let record =
        service.set_workspace_dir(&plugin_id, WorkspaceAccess::Write, "notes/out", true)?;
    assert_eq!(record.workspace.read, vec!["notes".to_string()]);
    assert_eq!(record.workspace.write, vec!["notes/out".to_string()]);
    // 根授权归一化为空串
    let record = service.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, ".", true)?;
    assert_eq!(
        record.workspace.read,
        vec!["notes".to_string(), String::new()]
    );
    let record = service.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, ".", false)?;
    assert_eq!(record.workspace.read, vec!["notes".to_string()]);

    for bad in ["../escape", "/abs", ".git", "notes/../secret", "notes//sub"] {
        assert!(
            service
                .set_workspace_dir(&plugin_id, WorkspaceAccess::Read, bad, true)
                .is_err(),
            "directory should be rejected: {bad}"
        );
    }
    let saved: AuthRecord = serde_json::from_str(&fs::read_to_string(
        workspace.join(".cogx").join("auth").join("local.demo.json"),
    )?)?;
    assert_eq!(saved.workspace.read, vec!["notes".to_string()]);
    assert_eq!(saved.workspace.write, vec!["notes/out".to_string()]);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：已解析路径的前缀判定按路径段比较，符号链接解析到未授权目录时被拒。
#[test]
fn checks_resolved_paths_and_symlink_escape() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-resolve")?;
    write_file(&workspace, "notes/a.txt", b"a")?;
    write_file(&workspace, "notes2/b.txt", b"b")?;
    write_file(&workspace, "private/secret.txt", b"s")?;
    let service = PermissionService::load(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;
    service.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, "notes", true)?;

    let resolved_a = fs::canonicalize(workspace.join("notes").join("a.txt"))?;
    let resolved_b = fs::canonicalize(workspace.join("notes2").join("b.txt"))?;
    let resolved_secret = fs::canonicalize(workspace.join("private").join("secret.txt"))?;
    let resolved_notes = fs::canonicalize(workspace.join("notes"))?;
    assert!(service.allows_resolved_path(&plugin_id, WorkspaceAccess::Read, &resolved_a));
    assert!(service.allows_resolved_path(&plugin_id, WorkspaceAccess::Read, &resolved_notes));
    assert!(!service.allows_resolved_path(&plugin_id, WorkspaceAccess::Read, &resolved_b));
    assert!(!service.allows_resolved_path(&plugin_id, WorkspaceAccess::Read, &resolved_secret));
    // write 集合为空，读写互不牵涉
    assert!(!service.allows_resolved_path(&plugin_id, WorkspaceAccess::Write, &resolved_a));

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            workspace.join("private"),
            workspace.join("notes").join("escape"),
        )?;
        let escaped = fs::canonicalize(workspace.join("notes").join("escape").join("secret.txt"))?;
        assert!(!service.allows_resolved_path(&plugin_id, WorkspaceAccess::Read, &escaped));

        // 授权目录本身是软链时按解析后的真实目录比较
        let mut grants = service.record(&plugin_id).workspace;
        grants.read = vec!["link".to_string()];
        let link = workspace.join("link");
        std::os::unix::fs::symlink(workspace.join("private"), &link)?;
        // 直接通过内部方法验证：重新加载文件记录
        let record_path = workspace.join(".cogx").join("auth").join("local.demo.json");
        let mut saved = service.record(&plugin_id);
        saved.workspace = grants;
        fs::write(&record_path, serde_json::to_string(&saved)?)?;
        let reloaded = PermissionService::load(&workspace);
        let resolved = fs::canonicalize(workspace.join("link").join("secret.txt"))?;
        assert!(reloaded.allows_resolved_path(&plugin_id, WorkspaceAccess::Read, &resolved));
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：配额更新持久化、拒绝 0 配额、reload_plugin 从磁盘重读并处理缺失。
#[test]
fn updates_quota_and_reloads_plugin_record() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-quota")?;
    let service = PermissionService::load(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;
    let record = service.set_quota_mb(&plugin_id, 256)?;
    assert_eq!(record.quota_mb, 256);
    assert!(service.set_quota_mb(&plugin_id, 0).is_err());

    let record_path = workspace.join(".cogx").join("auth").join("local.demo.json");
    let mut on_disk: AuthRecord = serde_json::from_str(&fs::read_to_string(&record_path)?)?;
    on_disk.quota_mb = 64;
    on_disk.network = vec!["api.example.com".to_string()];
    fs::write(&record_path, serde_json::to_string(&on_disk)?)?;
    // 内存未变，reload 后才同步
    assert_eq!(service.record(&plugin_id).quota_mb, 256);
    let reloaded = service.reload_plugin(&plugin_id);
    assert_eq!(reloaded.quota_mb, 64);
    assert_eq!(service.record(&plugin_id).quota_mb, 64);
    assert!(service.can_network(&plugin_id, "api.example.com"));

    let missing = PluginId::parse("local.missing")?;
    let fallback = service.reload_plugin(&missing);
    assert_eq!(fallback, AuthRecord::default());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：权限目录不可写时授予失败，内存保持原值。
#[test]
fn failed_persist_keeps_memory_unchanged() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-fail")?;
    // 用普通文件占住 auth 目录，任何创建/写入都会失败
    fs::remove_dir_all(workspace.join(".cogx").join("auth"))?;
    fs::write(workspace.join(".cogx").join("auth"), b"not a directory")?;
    let service = PermissionService::load(&workspace);
    assert!(service.load_warning().is_some());
    let plugin_id = PluginId::parse("local.demo")?;
    let result = service.set_network(&plugin_id, "api.example.com", true);
    assert!(result.is_err());
    assert!(service.record(&plugin_id).network.is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：根授权（空串）匹配工作区内任意真实路径，工作区外路径一律拒绝。
#[test]
fn root_grant_matches_workspace_but_not_outside() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-root")?;
    write_file(&workspace, "notes/a.txt", b"a")?;
    let outside = root.join("outside.txt");
    fs::write(&outside, b"o")?;
    let service = PermissionService::load(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;
    let record = service.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, "", true)?;
    assert_eq!(record.workspace.read, vec![String::new()]);
    let inside = fs::canonicalize(workspace.join("notes").join("a.txt"))?;
    let outside_canonical = fs::canonicalize(&outside)?;
    assert!(service.allows_resolved_path(&plugin_id, WorkspaceAccess::Read, &inside));
    assert!(!service.allows_resolved_path(&plugin_id, WorkspaceAccess::Read, &outside_canonical));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：清除授权记录会删除落盘文件并移除内存镜像，重复清除返回 false。
#[test]
fn clear_removes_auth_file_and_memory_record() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-clear")?;
    let service = PermissionService::load(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;
    let record = service.set_quota_mb(&plugin_id, 256)?;
    assert_eq!(record.quota_mb, 256);
    let auth_file = workspace.join(".cogx").join("auth").join("local.demo.json");
    assert!(auth_file.exists());

    assert!(service.clear(&plugin_id)?);
    assert!(!auth_file.exists());
    assert_eq!(service.record(&plugin_id), AuthRecord::default());
    assert!(!service.clear(&plugin_id)?);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：直接构造的授权记录规整辅助通过 setter 生效（WorkspaceGrants 默认值不受影响）。
#[test]
fn keeps_default_grants_shape() {
    let grants = WorkspaceGrants::default();
    assert!(grants.read.is_empty());
    assert!(grants.write.is_empty());
    assert!(matches!(
        WorkspaceAccess::parse("read"),
        Ok(WorkspaceAccess::Read)
    ));
    assert!(matches!(
        WorkspaceAccess::parse("write"),
        Ok(WorkspaceAccess::Write)
    ));
    assert!(WorkspaceAccess::parse("delete").is_err());
}
