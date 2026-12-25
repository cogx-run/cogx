// 权限单元测试：覆盖按需读取容错、授予/撤回落盘、目录范围判定与配额。

use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

use super::PermissionService;
use super::WorkspaceAccess;
use super::quota_mb_to_bytes;
use crate::contract::AuthRecord;
use crate::contract::PluginId;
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

// 覆盖：文件缺失时按默认未授权与 1024 MB 配额处理；写入文件后按需读取立即生效。
#[test]
fn reads_default_and_follows_file_changes() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-default")?;
    let service = PermissionService::new(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;
    let record = service.read_record(&plugin_id);
    assert_eq!(record, AuthRecord::default());
    assert_eq!(record.quota_mb, 1024);
    assert!(!record.csp.static_assets);
    assert_eq!(quota_mb_to_bytes(2), 2 * 1024 * 1024);

    let path = workspace.join(".cogx").join("auth").join("local.demo.json");
    fs::write(
        &path,
        r#"{"network":["api.github.com","127.0.0.1:8080"],"workspace":{"read":["notes"],"write":[]},"csp":{"static":true},"quota_mb":512}"#,
    )?;
    let updated = service.read_record(&plugin_id);
    assert_eq!(
        updated.network,
        vec!["api.github.com".to_string(), "127.0.0.1:8080".to_string()]
    );
    assert!(updated.csp.static_assets);
    assert_eq!(updated.quota_mb, 512);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：损坏或含非法字段的授权文件按默认值或过滤后处理。
#[test]
fn tolerates_corrupted_and_invalid_records() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-tolerate")?;
    let auth = workspace.join(".cogx").join("auth");
    fs::write(auth.join("local.beta.json"), "{broken")?;
    fs::write(
        auth.join("local.gamma.json"),
        r#"{"network":["bad host","api.example.com","api.example.com"],"workspace":{"read":["../escape","notes","notes"],"write":["."]},"quota_mb":0}"#,
    )?;

    let service = PermissionService::new(&workspace);
    assert_eq!(
        service.read_record(&PluginId::parse("local.beta")?),
        AuthRecord::default()
    );
    let gamma = service.read_record(&PluginId::parse("local.gamma")?);
    assert_eq!(gamma.network, vec!["api.example.com".to_string()]);
    assert_eq!(gamma.workspace.read, vec!["notes".to_string()]);
    assert_eq!(gamma.workspace.write, vec![String::new()]);
    assert_eq!(gamma.quota_mb, 1024);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：网络主机授予/撤回大小写归一、重复幂等、落盘后读取一致，非法主机被拒。
#[test]
fn grants_and_revokes_network_hosts_with_persistence() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-network")?;
    let service = PermissionService::new(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;

    let granted = service.set_network(&plugin_id, " API.GitHub.com ", true)?;
    assert_eq!(granted.network, vec!["api.github.com".to_string()]);
    let again = service.set_network(&plugin_id, "api.github.com", true)?;
    assert_eq!(again.network, vec!["api.github.com".to_string()]);
    assert_eq!(service.read_record(&plugin_id), again);

    service.set_network(&plugin_id, "api.example.com", true)?;
    let port_granted = service.set_network(&plugin_id, "127.0.0.1:8080", true)?;
    assert_eq!(
        port_granted.network,
        vec![
            "api.github.com".to_string(),
            "api.example.com".to_string(),
            "127.0.0.1:8080".to_string()
        ]
    );
    let revoked = service.set_network(&plugin_id, "api.github.com", false)?;
    assert_eq!(
        revoked.network,
        vec!["api.example.com".to_string(), "127.0.0.1:8080".to_string()]
    );
    assert!(service.set_network(&plugin_id, "bad host", true).is_err());
    assert!(
        service
            .set_network(&plugin_id, "127.0.0.1:0", true)
            .is_err()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：外部静态资源授权默认关闭，授予与撤回原子落盘后读取一致。
#[test]
fn grants_and_revokes_csp_static() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-csp")?;
    let service = PermissionService::new(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;

    assert!(!service.read_record(&plugin_id).csp.static_assets);
    let granted = service.set_csp_static(&plugin_id, true)?;
    assert!(granted.csp.static_assets);
    assert!(service.read_record(&plugin_id).csp.static_assets);
    let raw = fs::read_to_string(workspace.join(".cogx/auth/local.demo.json"))?;
    assert!(raw.contains("\"csp\": {") && raw.contains("\"static\": true"));

    let revoked = service.set_csp_static(&plugin_id, false)?;
    assert!(!revoked.csp.static_assets);
    assert!(!service.read_record(&plugin_id).csp.static_assets);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：多线程并发授予网络主机不丢失更新，落盘结果包含全部主机。
#[test]
fn concurrent_network_grants_keep_all_hosts() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-concurrent")?;
    let service = std::sync::Arc::new(PermissionService::new(&workspace));
    let plugin_id = PluginId::parse("local.demo")?;
    let mut handles = Vec::new();
    for index in 0..8 {
        let thread_service = std::sync::Arc::clone(&service);
        let thread_plugin = plugin_id.clone();
        handles.push(std::thread::spawn(move || -> anyhow::Result<()> {
            thread_service.set_network(
                &thread_plugin,
                &format!("api-{index}.example.com"),
                true,
            )?;
            Ok(())
        }));
    }
    for handle in handles {
        let outcome = handle
            .join()
            .map_err(|_| anyhow::anyhow!("permission thread panicked"))?;
        outcome?;
    }

    let record = service.read_record(&plugin_id);
    let mut actual = record.network.clone();
    actual.sort();
    let mut expected: Vec<String> = (0..8)
        .map(|index| format!("api-{index}.example.com"))
        .collect();
    expected.sort();
    assert_eq!(actual, expected);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：目录授权区分 read/write、根目录归一化、撤回落盘与配额校验。
#[test]
fn grants_workspace_dirs_and_quota() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-workspace")?;
    let service = PermissionService::new(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;

    service.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, "notes/", true)?;
    service.set_workspace_dir(&plugin_id, WorkspaceAccess::Write, ".", true)?;
    let record = service.read_record(&plugin_id);
    assert_eq!(record.workspace.read, vec!["notes".to_string()]);
    assert_eq!(record.workspace.write, vec![String::new()]);

    let revoked = service.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, "notes", false)?;
    assert!(revoked.workspace.read.is_empty());
    assert!(
        service
            .set_workspace_dir(&plugin_id, WorkspaceAccess::Write, "../escape", true)
            .is_err()
    );
    assert!(
        service
            .set_workspace_dir(&plugin_id, WorkspaceAccess::Write, "/abs", true)
            .is_err()
    );

    assert!(service.set_quota_mb(&plugin_id, 0).is_err());
    let updated = service.set_quota_mb(&plugin_id, 2048)?;
    assert_eq!(updated.quota_mb, 2048);
    assert_eq!(service.read_record(&plugin_id).quota_mb, 2048);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：清除授权文件返回释放字节数，重复清除返回 0。
#[test]
fn clears_record_file_once() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-clear")?;
    let service = PermissionService::new(&workspace);
    let plugin_id = PluginId::parse("local.demo")?;
    assert_eq!(service.clear_record(&plugin_id)?, 0);
    service.set_network(&plugin_id, "api.example.com", true)?;
    assert!(service.clear_record(&plugin_id)? > 0);
    assert_eq!(service.clear_record(&plugin_id)?, 0);
    assert_eq!(service.read_record(&plugin_id), AuthRecord::default());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：目录授权按已解析真实路径判定，读写分离且软链逃逸被拒。
#[test]
fn allows_resolved_paths_with_read_write_split() -> anyhow::Result<()> {
    let (root, workspace) = create_workspace("perm-scope")?;
    write_file(&workspace, "notes/a.txt", b"hello")?;
    write_file(&workspace, "private/secret.txt", b"secret")?;
    let outside = root.join("outside");
    fs::create_dir_all(&outside)?;
    fs::write(outside.join("secret.txt"), b"secret")?;

    let service = PermissionService::new(&workspace);
    let mut record = AuthRecord::default();
    record.workspace.read.push("notes".to_string());
    let canonical = fs::canonicalize(&workspace)?;
    let note = fs::canonicalize(workspace.join("notes").join("a.txt"))?;
    let secret = fs::canonicalize(workspace.join("private").join("secret.txt"))?;
    assert!(service.allows_resolved_path(&record, WorkspaceAccess::Read, &note));
    assert!(!service.allows_resolved_path(&record, WorkspaceAccess::Read, &secret));
    assert!(!service.allows_resolved_path(&record, WorkspaceAccess::Write, &note));

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let link = workspace.join("notes").join("escape.txt");
        symlink(outside.join("secret.txt"), &link)?;
        let resolved = fs::canonicalize(&link)?;
        assert!(!service.allows_resolved_path(&record, WorkspaceAccess::Read, &resolved));
    }
    assert!(!service.allows_resolved_path(&record, WorkspaceAccess::Read, &canonical.join("..")));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
