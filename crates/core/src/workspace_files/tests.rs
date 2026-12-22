// 工作区文件服务单元测试：覆盖授权判定、目录过滤、软删恢复、路径安全与大小上限。

use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use super::WorkspaceFiles;
use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::permission::PermissionService;
use crate::permission::WorkspaceAccess;
use crate::storage::MAX_STORAGE_FILE_BYTES;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use crate::trash::TrashService;

// 准备工作区、授权表与文件服务，返回（临时根, 工作区根, 服务）。
fn create_env(tag: &str) -> anyhow::Result<(PathBuf, PathBuf, WorkspaceFiles, PermissionService)> {
    let root = create_temp_root(tag)?;
    let workspace = root.join("workspace");
    fs::create_dir_all(workspace.join(".cogx").join("auth"))?;
    let permissions = PermissionService::new(&workspace);
    let files = WorkspaceFiles::new(&workspace);
    Ok((root, workspace, files, permissions))
}

// 在工作区根写入测试文件（自动建父目录）。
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

// 提取错误码，要求调用失败。
fn expect_error_code(result: anyhow::Result<()>, expected: ErrorCode) -> anyhow::Result<()> {
    match result {
        Ok(()) => Err(anyhow::anyhow!("operation should fail")),
        Err(error) => {
            assert_eq!(error_code(&error), Some(expected));
            Ok(())
        }
    }
}

// 覆盖：未授权时读写列删全部被拒；列表根目录默认空列表。
#[test]
fn denies_operations_without_grants() -> anyhow::Result<()> {
    let (root, workspace, files, permissions) = create_env("wsfiles-unauth")?;
    let plugin_id = PluginId::parse("local.demo")?;
    write_workspace_file(&workspace, "notes/a.txt", b"hello")?;

    let (entries, truncated) =
        files.list(&permissions, &permissions.read_record(&plugin_id), "")?;
    assert!(entries.is_empty());
    assert!(!truncated);
    assert_eq!(
        error_code(
            &files
                .list(&permissions, &permissions.read_record(&plugin_id), "notes")
                .unwrap_err()
        ),
        Some(ErrorCode::PermissionDenied)
    );
    assert_eq!(
        error_code(
            &files
                .read(
                    &permissions,
                    &permissions.read_record(&plugin_id),
                    "notes/a.txt"
                )
                .unwrap_err()
        ),
        Some(ErrorCode::PermissionDenied)
    );
    assert_eq!(
        error_code(
            &files
                .write(
                    &permissions,
                    &permissions.read_record(&plugin_id),
                    "notes/b.txt",
                    b"x"
                )
                .unwrap_err()
        ),
        Some(ErrorCode::PermissionDenied)
    );
    let trash = TrashService::load(&workspace);
    expect_error_code(
        files.delete(
            &permissions,
            &permissions.read_record(&plugin_id),
            "notes/a.txt",
            &trash,
            1000,
        ),
        ErrorCode::PermissionDenied,
    )?;
    assert!(workspace.join("notes").join("a.txt").exists());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：read 授权只开放读与列；write 授权只开放写与软删，两者互不牵涉。
#[test]
fn enforces_separate_read_and_write_grants() -> anyhow::Result<()> {
    let (root, workspace, files, permissions) = create_env("wsfiles-split")?;
    let plugin_id = PluginId::parse("local.demo")?;
    write_workspace_file(&workspace, "notes/a.txt", b"hello")?;
    write_workspace_file(&workspace, "private/secret.txt", b"secret")?;
    permissions.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, "notes", true)?;

    // 根列表只露出已授权的 notes，看不到 private
    let (root_entries, _) = files.list(&permissions, &permissions.read_record(&plugin_id), "")?;
    assert_eq!(root_entries.len(), 1);
    assert_eq!(root_entries[0].path, "notes");
    assert!(root_entries[0].is_directory);
    assert_eq!(root_entries[0].size, None);
    assert_eq!(root_entries[0].modified, None);

    let (notes_entries, _) =
        files.list(&permissions, &permissions.read_record(&plugin_id), "notes")?;
    assert_eq!(notes_entries.len(), 1);
    assert_eq!(notes_entries[0].path, "notes/a.txt");
    assert_eq!(notes_entries[0].size, Some(5));
    assert_eq!(
        files.read(
            &permissions,
            &permissions.read_record(&plugin_id),
            "notes/a.txt"
        )?,
        b"hello"
    );
    expect_error_code(
        files
            .read(
                &permissions,
                &permissions.read_record(&plugin_id),
                "private/secret.txt",
            )
            .map(|_| ()),
        ErrorCode::PermissionDenied,
    )?;
    expect_error_code(
        files.write(
            &permissions,
            &permissions.read_record(&plugin_id),
            "notes/b.txt",
            b"x",
        ),
        ErrorCode::PermissionDenied,
    )?;

    // 只给 write 授权后仍不能 list/read
    permissions.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, "notes", false)?;
    permissions.set_workspace_dir(&plugin_id, WorkspaceAccess::Write, "notes", true)?;
    expect_error_code(
        files
            .list(&permissions, &permissions.read_record(&plugin_id), "notes")
            .map(|_| ()),
        ErrorCode::PermissionDenied,
    )?;
    expect_error_code(
        files
            .read(
                &permissions,
                &permissions.read_record(&plugin_id),
                "notes/a.txt",
            )
            .map(|_| ()),
        ErrorCode::PermissionDenied,
    )?;
    files.write(
        &permissions,
        &permissions.read_record(&plugin_id),
        "notes/sub/b.txt",
        b"world",
    )?;
    assert_eq!(
        fs::read_to_string(workspace.join("notes").join("sub").join("b.txt"))?,
        "world"
    );

    // 删除走回收站软删，可原路复原
    let trash = TrashService::load(&workspace);
    files.delete(
        &permissions,
        &permissions.read_record(&plugin_id),
        "notes/a.txt",
        &trash,
        2000,
    )?;
    assert!(!workspace.join("notes").join("a.txt").exists());
    let snapshot = trash.snapshot();
    assert_eq!(snapshot.entries.len(), 1);
    trash.restore(&snapshot.entries[0].trash_name)?;
    assert_eq!(fs::read(workspace.join("notes").join("a.txt"))?, b"hello");

    // 删不存在的已授权路径视为成功
    files.delete(
        &permissions,
        &permissions.read_record(&plugin_id),
        "notes/missing.txt",
        &trash,
        3000,
    )?;
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：目录授权按路径段比较（notes 不匹配 notes2），符号链接逃逸到未授权目录被拒。
#[test]
fn checks_path_prefix_and_resolves_symlinks() -> anyhow::Result<()> {
    let (root, workspace, files, permissions) = create_env("wsfiles-symlink")?;
    let plugin_id = PluginId::parse("local.demo")?;
    write_workspace_file(&workspace, "notes2/b.txt", b"b")?;
    write_workspace_file(&workspace, "private/secret.txt", b"s")?;
    write_workspace_file(&workspace, "notes.txt", b"file-not-dir")?;
    permissions.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, "notes", true)?;
    permissions.set_workspace_dir(&plugin_id, WorkspaceAccess::Write, "notes", true)?;

    expect_error_code(
        files
            .read(
                &permissions,
                &permissions.read_record(&plugin_id),
                "notes2/b.txt",
            )
            .map(|_| ()),
        ErrorCode::PermissionDenied,
    )?;
    expect_error_code(
        files
            .read(
                &permissions,
                &permissions.read_record(&plugin_id),
                "notes.txt",
            )
            .map(|_| ()),
        ErrorCode::PermissionDenied,
    )?;
    // 目标不存在且在未授权目录下：同样拒绝而不是 NOT_FOUND
    expect_error_code(
        files
            .read(
                &permissions,
                &permissions.read_record(&plugin_id),
                "notes2/missing.txt",
            )
            .map(|_| ()),
        ErrorCode::PermissionDenied,
    )?;

    #[cfg(unix)]
    {
        fs::create_dir_all(workspace.join("notes"))?;
        std::os::unix::fs::symlink(
            workspace.join("private"),
            workspace.join("notes").join("escape"),
        )?;
        expect_error_code(
            files
                .read(
                    &permissions,
                    &permissions.read_record(&plugin_id),
                    "notes/escape/secret.txt",
                )
                .map(|_| ()),
            ErrorCode::PermissionDenied,
        )?;
        // 列表跳过符号链接，不暴露逃逸入口
        let (entries, _) =
            files.list(&permissions, &permissions.read_record(&plugin_id), "notes")?;
        assert!(entries.iter().all(|item| item.path != "notes/escape"));
        expect_error_code(
            files.write(
                &permissions,
                &permissions.read_record(&plugin_id),
                "notes/escape/new.txt",
                b"x",
            ),
            ErrorCode::PermissionDenied,
        )?;
        let trash = TrashService::load(&workspace);
        expect_error_code(
            files.delete(
                &permissions,
                &permissions.read_record(&plugin_id),
                "notes/escape/secret.txt",
                &trash,
                1000,
            ),
            ErrorCode::PermissionDenied,
        )?;
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：写入自动建父目录、拒绝隐藏路径与超 32 MB 文件；根授权可读写整个工作区。
#[test]
fn writes_and_validates_paths_and_size_limit() -> anyhow::Result<()> {
    let (root, workspace, files, permissions) = create_env("wsfiles-write")?;
    let plugin_id = PluginId::parse("local.demo")?;
    permissions.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, "", true)?;
    permissions.set_workspace_dir(&plugin_id, WorkspaceAccess::Write, "", true)?;

    files.write(
        &permissions,
        &permissions.read_record(&plugin_id),
        "docs/deep/a.txt",
        b"content",
    )?;
    assert_eq!(
        fs::read(workspace.join("docs").join("deep").join("a.txt"))?,
        b"content"
    );
    assert_eq!(
        files.read(
            &permissions,
            &permissions.read_record(&plugin_id),
            "docs/deep/a.txt"
        )?,
        b"content"
    );
    for bad in [
        "../escape.txt",
        ".git/config",
        ".cogx/plugins.json",
        "docs//a.txt",
    ] {
        assert!(
            files
                .write(
                    &permissions,
                    &permissions.read_record(&plugin_id),
                    bad,
                    b"x"
                )
                .is_err(),
            "path should be rejected: {bad}"
        );
    }
    let too_large = vec![b'a'; usize::try_from(MAX_STORAGE_FILE_BYTES + 1)?];
    expect_error_code(
        files.write(
            &permissions,
            &permissions.read_record(&plugin_id),
            "big.bin",
            &too_large,
        ),
        ErrorCode::TooLarge,
    )?;
    // 目标是已有目录时拒绝写入
    fs::create_dir_all(workspace.join("docs").join("dir"))?;
    assert!(
        files
            .write(
                &permissions,
                &permissions.read_record(&plugin_id),
                "docs/dir",
                b"x"
            )
            .is_err()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：目录浏览只返回真实子目录，跳过隐藏目录、文件与符号链接。
#[test]
fn lists_directories_skipping_hidden_and_symlinks() -> anyhow::Result<()> {
    let (root, workspace, files, _permissions) = create_env("wsfiles-dirs")?;
    write_workspace_file(&workspace, "notes/a.txt", b"a")?;
    write_workspace_file(&workspace, "notes/sub/b.txt", b"b")?;
    write_workspace_file(&workspace, "private/secret.txt", b"s")?;
    write_workspace_file(&workspace, "root.txt", b"r")?;
    write_workspace_file(&workspace, ".hidden/a.txt", b"h")?;
    assert_eq!(files.list_directories("")?, vec!["notes", "private"]);
    assert_eq!(files.list_directories("notes")?, vec!["notes/sub"]);
    assert_eq!(files.list_directories("missing")?, Vec::<String>::new());
    assert!(files.list_directories("../outside").is_err());
    assert!(files.list_directories(".hidden").is_err());

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            workspace.join("private"),
            workspace.join("notes").join("link"),
        )?;
        assert_eq!(files.list_directories("notes")?, vec!["notes/sub"]);
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：根目录列表按已授权子目录过滤，文件与目录混合时只露出授权项。
#[test]
fn filters_root_listing_by_subdirectory_grants() -> anyhow::Result<()> {
    let (root, workspace, files, permissions) = create_env("wsfiles-filter")?;
    let plugin_id = PluginId::parse("local.demo")?;
    write_workspace_file(&workspace, "notes/a.txt", b"a")?;
    write_workspace_file(&workspace, "notes/sub/b.txt", b"b")?;
    write_workspace_file(&workspace, "private/secret.txt", b"s")?;
    write_workspace_file(&workspace, "root.txt", b"r")?;
    write_workspace_file(&workspace, ".hidden/a.txt", b"h")?;
    permissions.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, "notes", true)?;
    permissions.set_workspace_dir(&plugin_id, WorkspaceAccess::Read, "root.txt", true)?;

    let (entries, truncated) =
        files.list(&permissions, &permissions.read_record(&plugin_id), "")?;
    assert!(!truncated);
    let paths: Vec<&str> = entries.iter().map(|item| item.path.as_str()).collect();
    assert_eq!(paths, vec!["notes", "root.txt"]);
    // 授权到文件本身时读取它可行
    assert_eq!(
        files.read(
            &permissions,
            &permissions.read_record(&plugin_id),
            "root.txt"
        )?,
        b"r"
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：同一路径并发写入按路径串行化，最终内容完整、不残留临时文件且写锁被回收。
#[test]
fn serializes_concurrent_writes_to_same_path() -> anyhow::Result<()> {
    let (root, workspace, files, permissions) = create_env("wsfiles-concurrent")?;
    let plugin_id = PluginId::parse("local.demo")?;
    permissions.set_workspace_dir(&plugin_id, WorkspaceAccess::Write, "", true)?;
    let auth = permissions.read_record(&plugin_id);
    let files = Arc::new(files);
    let permissions = Arc::new(permissions);
    let mut handles = Vec::new();
    for index in 0..4u8 {
        let thread_files = Arc::clone(&files);
        let thread_permissions = Arc::clone(&permissions);
        let thread_auth = auth.clone();
        handles.push(std::thread::spawn(move || -> anyhow::Result<()> {
            let payload = vec![b'a' + index; 4096];
            for _ in 0..8 {
                thread_files.write(
                    &thread_permissions,
                    &thread_auth,
                    "notes/concurrent.txt",
                    &payload,
                )?;
            }
            Ok(())
        }));
    }
    for handle in handles {
        match handle.join() {
            Ok(result) => result?,
            Err(_) => return Err(anyhow::anyhow!("writer thread panicked")),
        }
    }
    let content = fs::read(workspace.join("notes").join("concurrent.txt"))?;
    assert_eq!(content.len(), 4096);
    let first = content[0];
    assert!(content.iter().all(|byte| *byte == first));
    assert_eq!(files.tracked_write_locks(), 0);
    for entry in fs::read_dir(workspace.join("notes"))? {
        let name = entry?.file_name().to_string_lossy().to_string();
        assert!(
            !name.contains(".cogx-tmp-"),
            "temp file left behind: {name}"
        );
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
