use std::fs;

use super::MAX_STORAGE_FILE_BYTES;
use super::StorageService;
use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::error::CogxError;
use crate::test_support::create_temp_root;

fn plugin_id() -> anyhow::Result<PluginId> {
    PluginId::parse("local.alpha")
}

fn service_with_quota(root: &std::path::Path, quota: u64) -> StorageService {
    StorageService::with_limits(root.join("storage"), quota, 3)
}

fn error_code(error: &anyhow::Error) -> Option<ErrorCode> {
    error.downcast_ref::<CogxError>().map(|value| value.code)
}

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
