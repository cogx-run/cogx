// 原子写入与按路径串行锁的单元测试。

use super::AtomicFileWriter;
use super::write_atomic;
use crate::test_support::create_temp_root;
use cogx_fs as fs;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

// 覆盖：覆盖写替换内容且不残留临时文件，失败路径同样清理临时文件。
#[test]
fn write_atomic_replaces_content_and_cleans_temp_files() -> anyhow::Result<()> {
    let root = create_temp_root("file-atomic")?;
    let target = root.join("nested").join("data.txt");
    write_atomic(&target, b"first")?;
    assert_eq!(fs::read(&target)?, b"first");

    write_atomic(&target, b"second-longer")?;
    assert_eq!(fs::read(&target)?, b"second-longer");

    let mut names: Vec<String> = Vec::new();
    for entry in fs::read_dir(root.join("nested"))? {
        let entry = entry?;
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    assert_eq!(names, vec!["data.txt".to_string()]);

    // 目标变成目录时替换失败，临时文件必须被清理。
    let directory_target = root.join("dir-target");
    fs::create_dir_all(&directory_target)?;
    assert!(write_atomic(&directory_target, b"x").is_err());
    assert!(directory_target.is_dir());
    let mut root_names: Vec<String> = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        root_names.push(entry.file_name().to_string_lossy().into_owned());
    }
    root_names.sort();
    assert_eq!(
        root_names,
        vec!["dir-target".to_string(), "nested".to_string()]
    );

    // 父路径是文件时创建目录失败，不产生临时文件。
    let blocker = root.join("blocker");
    fs::write(&blocker, "file")?;
    assert!(write_atomic(&blocker.join("child.txt"), b"x").is_err());
    assert_eq!(fs::read(&blocker)?, b"file");

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：顺序写完后锁表条目被回收，不随写入次数增长。
#[test]
fn atomic_writer_tracks_and_releases_locks() -> anyhow::Result<()> {
    let root = create_temp_root("file-writer-single")?;
    let writer = AtomicFileWriter::new();
    let target = root.join("value.txt");
    writer.write(&target, b"one")?;
    assert_eq!(writer.tracked_lock_count(), 0);
    writer.write(&target, b"two")?;
    assert_eq!(writer.tracked_lock_count(), 0);
    assert_eq!(fs::read(&target)?, b"two");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：并发读写期间只可能读到完整的 A 或 B 内容，不出现半截或混合文件。
#[test]
fn concurrent_writes_never_produce_partial_file() -> anyhow::Result<()> {
    let root = create_temp_root("file-writer-concurrent")?;
    let target = root.join("data.bin");
    let writer = Arc::new(AtomicFileWriter::new());
    let payload_a = vec![b'a'; 64 * 1024];
    let payload_b = vec![b'b'; 64 * 1024];
    writer.write(&target, &payload_a)?;

    let done = Arc::new(AtomicBool::new(false));
    let reader_done = Arc::clone(&done);
    let reader_target = target.clone();
    let reader = std::thread::spawn(move || -> anyhow::Result<usize> {
        let mut reads = 0usize;
        while !reader_done.load(Ordering::SeqCst) {
            let bytes = match fs::read(&reader_target) {
                Ok(bytes) => bytes,
                // Windows 上并发替换目标文件时，读取可能短暂观察到文件不存在或共享冲突，重试即可。
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied
                    ) =>
                {
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            if bytes.len() != 64 * 1024 {
                return Err(anyhow::anyhow!("partial file length: {}", bytes.len()));
            }
            let first = bytes[0];
            if first != b'a' && first != b'b' {
                return Err(anyhow::anyhow!("unexpected first byte: {first}"));
            }
            for byte in &bytes {
                if *byte != first {
                    return Err(anyhow::anyhow!("mixed content detected"));
                }
            }
            reads += 1;
        }
        Ok(reads)
    });

    let mut handles = Vec::new();
    for index in 0..4 {
        let writer_handle = Arc::clone(&writer);
        let target_handle = target.clone();
        let payload = if index % 2 == 0 {
            payload_a.clone()
        } else {
            payload_b.clone()
        };
        handles.push(std::thread::spawn(move || -> anyhow::Result<()> {
            for _ in 0..30 {
                writer_handle.write(&target_handle, &payload)?;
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
    done.store(true, Ordering::SeqCst);
    let reads = match reader.join() {
        Ok(result) => result?,
        Err(_) => return Err(anyhow::anyhow!("reader thread panicked")),
    };
    assert!(reads > 0);
    assert_eq!(writer.tracked_lock_count(), 0);

    let mut names: Vec<String> = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    assert_eq!(names, vec!["data.bin".to_string()]);
    let final_bytes = fs::read(&target)?;
    assert_eq!(final_bytes.len(), 64 * 1024);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
