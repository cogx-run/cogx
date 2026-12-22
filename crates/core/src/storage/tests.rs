// 存储服务单元测试：覆盖读写、列表、配额、取消/软链边界与并发写入。

use cogx_fs as fs;

use super::MAX_STORAGE_FILE_BYTES;
use super::StorageService;
use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::error::CogxError;
use crate::test_support::create_temp_root;

// 固定测试插件标识。
fn plugin_id() -> anyhow::Result<PluginId> {
    PluginId::parse("local.alpha")
}

// 构造独立存储根，并把列表条数上限压到 3 便于验证截断。
fn service_with_quota(root: &std::path::Path, quota: u64) -> StorageService {
    StorageService::with_limits(root.join("storage"), quota, 3)
}

// 提取错误链上的 CogxError 错误码，供断言分类。
fn error_code(error: &anyhow::Error) -> Option<ErrorCode> {
    error.downcast_ref::<CogxError>().map(|value| value.code)
}

// 覆盖：文本与二进制写入可读回，覆盖写按差值计配额，删除递归且删不存在幂等。
#[test]
fn writes_reads_and_deletes_text_and_binary() -> anyhow::Result<()> {
    let root = create_temp_root("storage-basic")?;
    let service = service_with_quota(&root, 1024);
    let plugin = plugin_id()?;

    assert_eq!(service.usage(&plugin)?.used, 0);
    service.write(&plugin, "notes/a.txt", "hello".as_bytes())?;
    service.write(&plugin, "saves/slot1", &[0, 1, 2, 255, 128])?;
    assert_eq!(service.read(&plugin, "notes/a.txt")?, b"hello");
    assert_eq!(
        service.read(&plugin, "saves/slot1")?,
        vec![0, 1, 2, 255, 128]
    );
    assert_eq!(service.usage(&plugin)?.used, 10);

    // 覆盖写替换容量而非累加
    service.write(&plugin, "notes/a.txt", "world!".as_bytes())?;
    assert_eq!(service.usage(&plugin)?.used, 11);

    // 删不存在幂等、删目录递归、删根非法
    service.delete(&plugin, "no/such/file")?;
    service.delete(&plugin, "saves")?;
    assert!(service.read(&plugin, "saves/slot1").is_err());
    assert_eq!(service.usage(&plugin)?.used, 6);
    let root_delete = service.delete(&plugin, "").expect_err("delete root");
    assert_eq!(error_code(&root_delete), Some(ErrorCode::InvalidArgument));
    let dot_delete = service.delete(&plugin, ".").expect_err("delete dot");
    assert_eq!(error_code(&dot_delete), Some(ErrorCode::InvalidArgument));

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：缺失返回 NOT_FOUND，目录/文件冲突与非法路径返回 INVALID_ARGUMENT。
#[test]
fn read_missing_and_invalid_paths_return_expected_codes() -> anyhow::Result<()> {
    let root = create_temp_root("storage-errors")?;
    let service = service_with_quota(&root, 1024);
    let plugin = plugin_id()?;

    let missing = service.read(&plugin, "missing").expect_err("missing read");
    assert_eq!(error_code(&missing), Some(ErrorCode::NotFound));

    service.write(&plugin, "dir/file", b"x")?;
    let dir_read = service.read(&plugin, "dir").expect_err("dir read");
    assert_eq!(error_code(&dir_read), Some(ErrorCode::InvalidArgument));

    let dir_write = service.write(&plugin, "dir", b"x").expect_err("dir write");
    assert_eq!(error_code(&dir_write), Some(ErrorCode::InvalidArgument));

    service.write(&plugin, "parent", b"x")?;
    let parent_file = service
        .write(&plugin, "parent/child", b"x")
        .expect_err("parent file");
    assert_eq!(error_code(&parent_file), Some(ErrorCode::InvalidArgument));

    let invalid_paths = [
        "",
        "../escape",
        ".hidden",
        "a/.b",
        "con",
        "a//b",
        "bad?name",
    ];
    for path in invalid_paths {
        let error = service.write(&plugin, path, b"x").expect_err(path);
        assert_eq!(
            error_code(&error),
            Some(ErrorCode::InvalidArgument),
            "path={path}"
        );
    }
    let too_long = "a".repeat(201);
    assert_eq!(
        error_code(&service.write(&plugin, &too_long, b"x").expect_err("long")),
        Some(ErrorCode::InvalidArgument)
    );

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：单文件 32 MB 上限与总配额同时生效，覆盖写按增量计算配额。
#[test]
fn enforces_file_size_and_total_quota() -> anyhow::Result<()> {
    let root = create_temp_root("storage-quota")?;
    let service = service_with_quota(&root, 10);
    let plugin = plugin_id()?;

    service.write(&plugin, "a", b"123456")?;
    let quota_error = service.write(&plugin, "b", b"12345").expect_err("quota");
    assert_eq!(error_code(&quota_error), Some(ErrorCode::TooLarge));
    assert_eq!(service.usage(&plugin)?.used, 6);

    // 覆盖已有文件按差值算配额，6 + 4 = 10 正好允许
    service.write(&plugin, "a", b"1234567890")?;
    assert_eq!(service.usage(&plugin)?.used, 10);

    let huge = vec![0u8; (MAX_STORAGE_FILE_BYTES + 1) as usize];
    let huge_error = service.write(&plugin, "huge", &huge).expect_err("huge");
    assert_eq!(error_code(&huge_error), Some(ErrorCode::TooLarge));
    assert_eq!(service.usage(&plugin)?.used, 10);
    Ok(())
}

// 覆盖：列表按路径升序、目录不带 size/modified、超上限截断并标记 truncated。
#[test]
fn lists_sorted_entries_and_truncates() -> anyhow::Result<()> {
    let root = create_temp_root("storage-list")?;
    let service = service_with_quota(&root, 1024);
    let plugin = plugin_id()?;

    service.write(&plugin, "b.txt", b"11")?;
    service.write(&plugin, "a.txt", b"1")?;
    service.write(&plugin, "saves/slot1", b"123")?;
    fs::write(
        root.join("storage").join(plugin.as_str()).join(".hidden"),
        b"x",
    )?;

    let (entries, truncated) = service.list(&plugin, "")?;
    assert!(!truncated);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].path, "a.txt");
    assert!(!entries[0].is_directory);
    assert_eq!(entries[0].size, Some(1));
    assert!(entries[0].modified.is_some());
    assert_eq!(entries[1].path, "b.txt");
    assert_eq!(entries[2].path, "saves");
    assert!(entries[2].is_directory);
    assert_eq!(entries[2].size, None);
    assert_eq!(entries[2].modified, None);

    let (saves, truncated) = service.list(&plugin, "saves")?;
    assert!(!truncated);
    assert_eq!(saves.len(), 1);
    assert_eq!(saves[0].path, "saves/slot1");
    assert_eq!(saves[0].size, Some(3));

    // 超过 max_list_entries=3 时截断并标记
    service.write(&plugin, "c.txt", b"1")?;
    let (entries, truncated) = service.list(&plugin, "")?;
    assert!(truncated);
    assert_eq!(entries.len(), 3);

    // 不存在的目录返回空数组；目标是文件返回非法参数
    let (missing, truncated) = service.list(&plugin, "missing")?;
    assert!(missing.is_empty());
    assert!(!truncated);
    assert_eq!(
        error_code(&service.list(&plugin, "a.txt").expect_err("file list")),
        Some(ErrorCode::InvalidArgument)
    );

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：内存计数滞后时可通过重新扫描对齐磁盘真实占用。
#[test]
fn rescans_usage_after_external_disk_changes() -> anyhow::Result<()> {
    let root = create_temp_root("storage-rescan")?;
    let service = service_with_quota(&root, 1024);
    let plugin = plugin_id()?;

    service.write(&plugin, "a", b"123")?;
    assert_eq!(service.usage(&plugin)?.used, 3);
    let disk_path = root.join("storage").join(plugin.as_str()).join("b");
    fs::write(&disk_path, b"12345")?;
    assert_eq!(service.usage(&plugin)?.used, 3);
    assert_eq!(service.initialize_usage(&plugin)?, 8);
    assert_eq!(service.usage(&plugin)?.used, 8);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：多线程并发覆盖写后占用统计与文件内容保持一致。
#[test]
fn concurrent_writes_keep_quota_and_content_consistent() -> anyhow::Result<()> {
    let root = create_temp_root("storage-concurrent")?;
    let service = std::sync::Arc::new(service_with_quota(&root, 1024));
    let plugin = plugin_id()?;
    let mut handles = Vec::new();
    for index in 0..8 {
        let service = std::sync::Arc::clone(&service);
        let plugin = plugin.clone();
        handles.push(std::thread::spawn(move || -> anyhow::Result<()> {
            for round in 0..10 {
                let path = format!("p{index}");
                let payload = format!("{index}-{round}");
                service.write(&plugin, &path, payload.as_bytes())?;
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
    let usage = service.usage(&plugin)?;
    assert!(usage.used <= usage.quota);
    assert_eq!(usage.used, 8 * 3);
    for index in 0..8 {
        assert_eq!(service.read(&plugin, &format!("p{index}"))?.len(), 3);
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：根外软链读写与删除被拒、列表/扫描跳过软链、删除根内软链只删链接。
#[cfg(unix)]
#[test]
fn symlink_escape_is_rejected_and_symlinks_are_skipped() -> anyhow::Result<()> {
    use std::os::unix::fs::symlink;

    let root = create_temp_root("storage-symlink")?;
    let service = service_with_quota(&root, 1024);
    let plugin = plugin_id()?;
    service.write(&plugin, "keep.txt", b"abc")?;
    service.write(&plugin, "target.txt", b"zz")?;
    let plugin_root = root.join("storage").join(plugin.as_str());
    let outside = root.join("outside");
    fs::create_dir_all(&outside)?;
    fs::write(outside.join("secret.txt"), b"secret")?;

    // 指向根外的软链文件与目录：读写都被拒，外部文件保持原样
    symlink(outside.join("secret.txt"), plugin_root.join("leak.txt"))?;
    symlink(&outside, plugin_root.join("leakdir"))?;
    for path in ["leak.txt", "leakdir/secret.txt"] {
        let read_error = service
            .read(&plugin, path)
            .expect_err("read outward symlink");
        assert_eq!(
            error_code(&read_error),
            Some(ErrorCode::InvalidArgument),
            "read {path}"
        );
        let write_error = service
            .write(&plugin, path, b"x")
            .expect_err("write outward symlink");
        assert_eq!(
            error_code(&write_error),
            Some(ErrorCode::InvalidArgument),
            "write {path}"
        );
    }
    assert_eq!(fs::read(outside.join("secret.txt"))?, b"secret");

    // 列表与占用扫描跳过软链条目，不统计根外文件
    let (entries, _) = service.list(&plugin, "")?;
    let names: Vec<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(names, vec!["keep.txt", "target.txt"]);
    assert_eq!(service.initialize_usage(&plugin)?, 5);

    // 删除指向根外的软链被拒，链接与目标都不受影响
    let delete_error = service
        .delete(&plugin, "leakdir")
        .expect_err("delete outward symlink");
    assert_eq!(error_code(&delete_error), Some(ErrorCode::InvalidArgument));
    assert!(outside.join("secret.txt").is_file());

    // 指向根内的软链：删除只移除链接本身，不删被指向的文件
    symlink(
        plugin_root.join("target.txt"),
        plugin_root.join("alias.txt"),
    )?;
    service.delete(&plugin, "alias.txt")?;
    assert!(fs::symlink_metadata(plugin_root.join("alias.txt")).is_err());
    assert_eq!(service.read(&plugin, "target.txt")?, b"zz");
    assert_eq!(service.usage(&plugin)?.used, 5);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：插件存储根是软链时读写列删都拒绝，且不触碰根外目录。
#[cfg(unix)]
#[test]
fn rejects_symlink_plugin_root() -> anyhow::Result<()> {
    use std::os::unix::fs::symlink;

    let root = create_temp_root("storage-root-symlink")?;
    let service = service_with_quota(&root, 1024);
    let plugin = plugin_id()?;
    let outside = root.join("outside");
    fs::create_dir_all(&outside)?;
    fs::write(outside.join("secret.txt"), b"secret")?;
    fs::create_dir_all(root.join("storage"))?;
    symlink(&outside, root.join("storage").join(plugin.as_str()))?;

    let write_error = service
        .write(&plugin, "data.txt", b"x")
        .expect_err("write symlink root");
    assert_eq!(error_code(&write_error), Some(ErrorCode::InvalidArgument));
    let read_error = service
        .read(&plugin, "secret.txt")
        .expect_err("read symlink root");
    assert_eq!(error_code(&read_error), Some(ErrorCode::InvalidArgument));
    let delete_error = service
        .delete(&plugin, "secret.txt")
        .expect_err("delete symlink root");
    assert_eq!(error_code(&delete_error), Some(ErrorCode::InvalidArgument));
    let list_error = service.list(&plugin, "").expect_err("list symlink root");
    assert_eq!(error_code(&list_error), Some(ErrorCode::InvalidArgument));
    // 占用扫描跳过软链，不统计根外文件，也不写入外部目录
    assert_eq!(service.initialize_usage(&plugin)?, 0);
    assert!(!outside.join("data.txt").exists());
    assert_eq!(fs::read(outside.join("secret.txt"))?, b"secret");

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：重置数据删除存储目录并把内存占用归零，重复重置返回 0。
#[test]
fn reset_clears_storage_directory_and_usage() -> anyhow::Result<()> {
    let root = create_temp_root("storage-reset")?;
    let service = service_with_quota(&root, 100);
    let plugin = PluginId::parse("local.alpha")?;
    service.write(&plugin, "data.bin", b"12345")?;
    assert_eq!(service.usage(&plugin)?.used, 5);

    assert_eq!(service.reset(&plugin)?, 5);
    assert_eq!(service.usage(&plugin)?.used, 0);
    assert!(!root.join("local.alpha").exists());
    assert_eq!(service.reset(&plugin)?, 0);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：按插件覆盖配额生效，usage 返回覆盖值，超配额写入被拒，其它插件仍用默认配额。
#[test]
fn per_plugin_quota_overrides_default() -> anyhow::Result<()> {
    let root = create_temp_root("storage-plugin-quota")?;
    let service = service_with_quota(&root, 100);
    let alpha = PluginId::parse("local.alpha")?;
    let beta = PluginId::parse("local.beta")?;
    assert_eq!(service.usage(&alpha)?.quota, 100);
    service.set_quota(&alpha, 10);
    assert_eq!(service.usage(&alpha)?.quota, 10);

    let too_big = vec![b'a'; 11];
    let error = service
        .write(&alpha, "big", &too_big)
        .expect_err("over plugin quota");
    assert_eq!(error_code(&error), Some(ErrorCode::TooLarge));
    service.write(&alpha, "fits", b"0123456789")?;
    assert_eq!(service.usage(&alpha)?.used, 10);

    // 其它插件仍使用默认配额
    assert_eq!(service.usage(&beta)?.quota, 100);
    service.write(&beta, "data", &[b'b'; 20])?;
    assert_eq!(service.usage(&beta)?.used, 20);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
