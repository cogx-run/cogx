// 缓存管理（导入会话列表、清理与清空）的单元测试。

use super::cache_report;
use super::clean_import_sessions;
use super::clear_cache;
use super::list_import_sessions;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::import::ImportHistoryEntry;
use crate::import::ImportKind;
use crate::import::ImportSessionStatus;
use crate::import::ImportedPluginRecord;
use crate::import::create_session;
use crate::import::save_session_meta;
use crate::test_support::create_temp_root;
use cogx_fs as fs;

// 覆盖：列出会话（含导入历史）、损坏会话单独标记，按会话清理与清空缓存生效。
#[test]
fn lists_cleans_and_clears_cache_sessions() -> anyhow::Result<()> {
    let root = create_temp_root("cache-ops")?;
    let cache_root = root.join("cache");
    let import_root = cache_root.join("import");
    let (first_id, mut first_meta) =
        create_session(&import_root, ImportKind::Zip, "demo.zip", Some(10), 100)?;
    first_meta.status = ImportSessionStatus::Imported;
    first_meta.size_bytes = 10;
    first_meta.file_count = 1;
    first_meta.updated_at = 200;
    first_meta.imports.push(ImportHistoryEntry {
        workspace_id: WorkspaceId::parse("w-00")?,
        imported_at: 200,
        plugins: vec![ImportedPluginRecord {
            source: SourceId::local(),
            plugin_name: PluginName::parse("demo")?,
        }],
        themes: Vec::new(),
    });
    save_session_meta(&import_root, &first_id, &first_meta)?;
    // 往会话目录里写点内容，验证目录体积统计
    let session_dir = import_root.join(&first_id);
    fs::write(session_dir.join("package.zip"), vec![0u8; 16])?;

    let (second_id, _second_meta) =
        create_session(&import_root, ImportKind::Html, "single.html", None, 150)?;
    // 损坏会话：合法 staging 目录但没有 meta.json
    let corrupted_id = "0123456789abcdef0123456789abcdef";
    let corrupted_dir = import_root.join(corrupted_id);
    fs::create_dir_all(&corrupted_dir)?;
    fs::write(corrupted_dir.join("junk.bin"), b"junk")?;
    // 非法的目录名不参与会话列表
    fs::create_dir_all(import_root.join("not-a-staging-id"))?;

    let sessions = list_import_sessions(&import_root)?;
    assert_eq!(sessions.len(), 3);
    let first = sessions
        .iter()
        .find(|item| item.staging_id == first_id)
        .ok_or_else(|| anyhow::anyhow!("first session missing"))?;
    assert_eq!(first.kind, "zip");
    assert_eq!(first.status, "imported");
    assert_eq!(first.source_name, "demo.zip");
    assert!(first.dir_bytes >= 16);
    assert_eq!(first.imports.len(), 1);
    assert_eq!(first.imports[0].plugins[0].plugin_name.as_str(), "demo");

    let corrupted = sessions
        .iter()
        .find(|item| item.staging_id == corrupted_id)
        .ok_or_else(|| anyhow::anyhow!("corrupted session missing"))?;
    assert_eq!(corrupted.status, "corrupted");
    assert_eq!(corrupted.dir_bytes, 4);

    let report = cache_report(&cache_root, &import_root, 1, 50)?;
    assert!(report.total_bytes >= 20);
    assert_eq!(report.sessions.len(), 3);
    assert_eq!(report.total, 3);
    assert_eq!(report.page, 1);
    assert_eq!(report.page_size, 50);
    assert!(!report.has_more);
    assert!(report.cache_root.ends_with("cache"));

    // 分页：每页 2 条，第一页有更多，第二页只剩 1 条。
    let first_page = cache_report(&cache_root, &import_root, 1, 2)?;
    assert_eq!(first_page.sessions.len(), 2);
    assert!(first_page.has_more);
    assert_eq!(first_page.total, 3);
    let second_page = cache_report(&cache_root, &import_root, 2, 2)?;
    assert_eq!(second_page.sessions.len(), 1);
    assert!(!second_page.has_more);

    // 清理单个会话（含损坏会话）
    let cleaned =
        clean_import_sessions(&import_root, &[second_id.clone(), corrupted_id.to_string()])?;
    assert_eq!(cleaned.removed_sessions, 2);
    assert!(cleaned.freed_bytes >= 4);
    assert!(!session_dir_contains(&import_root, &second_id));
    assert!(!import_root.join(corrupted_id).exists());
    assert!(import_root.join(&first_id).exists());

    // 非法 staging_id 直接拒绝，不删除任何会话
    assert!(clean_import_sessions(&import_root, &["../bad".to_string()]).is_err());
    assert!(import_root.join(&first_id).exists());

    // 清空缓存：删除全部顶层条目
    fs::write(cache_root.join("download.bin"), b"1234")?;
    let cleared = clear_cache(&cache_root)?;
    assert!(cleared.removed_sessions >= 2);
    assert!(cleared.freed_bytes >= 20);
    assert!(!import_root.join(&first_id).exists());
    assert!(!cache_root.join("download.bin").exists());
    assert!(cache_root.exists());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 判断会话目录是否仍存在。
fn session_dir_contains(import_root: &std::path::Path, staging_id: &str) -> bool {
    import_root.join(staging_id).exists()
}
