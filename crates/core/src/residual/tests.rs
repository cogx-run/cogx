// 残留数据扫描与清理的单元测试。

use super::ResidualCleanupOutcome;
use super::cleanup_all_residuals;
use super::clear_auth;
use super::clear_backups;
use super::clear_config;
use super::clear_storage;
use super::scan_residuals;
use crate::contract::PluginId;
use crate::test_support::create_temp_root;
use cogx_fs as fs;
use std::collections::BTreeSet;

// 在 `.cogx/<dir>/` 下写入测试残留内容。
fn write_residual(
    workspace: &std::path::Path,
    dir: &str,
    name: &str,
    content: &[u8],
) -> anyhow::Result<()> {
    let target = workspace.join(".cogx").join(dir).join(name);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, content)?;
    Ok(())
}

// 覆盖：扫描 union 减去收藏，标出来源与体积；单类清理与一键清理都只动残留。
#[test]
fn scans_and_cleans_residual_data() -> anyhow::Result<()> {
    let root = create_temp_root("residual-scan")?;
    // 收藏插件 local.keep 的数据不应出现在残留里
    write_residual(&root, "storage", "local.keep/data.bin", b"keep")?;
    write_residual(&root, "config", "local.keep.json", b"{}")?;
    // 未收藏的 local.ghost 有数据/授权/配置/备份
    write_residual(&root, "storage", "local.ghost/data.bin", b"123456")?;
    write_residual(&root, "auth", "local.ghost.json", b"{\"quota_mb\":1024}")?;
    write_residual(&root, "config", "local.ghost.json", b"{\"a\":1}")?;
    write_residual(
        &root,
        "backups/plugins",
        "local.ghost/v1/index.html",
        b"backup",
    )?;
    // 已收藏但本机有代码的 local.installed 有残留也不该被扫出来
    write_residual(&root, "storage", "local.installed/data", b"x")?;
    // 非法目录名直接忽略
    write_residual(&root, "storage", "Bad_Name/data", b"x")?;

    let mut favorited: BTreeSet<PluginId> = BTreeSet::new();
    favorited.insert(PluginId::parse("local.keep")?);
    favorited.insert(PluginId::parse("local.installed")?);
    let mut installed: BTreeSet<PluginId> = BTreeSet::new();
    installed.insert(PluginId::parse("local.keep")?);
    installed.insert(PluginId::parse("local.installed")?);

    let entries = scan_residuals(&root, &favorited, &installed)?;
    assert_eq!(entries.len(), 1);
    let ghost = &entries[0];
    assert_eq!(ghost.plugin_id.as_str(), "local.ghost");
    assert_eq!(ghost.plugin_name.as_str(), "ghost");
    assert_eq!(ghost.source.as_str(), "local");
    assert!(!ghost.has_code);
    assert!(ghost.has_storage);
    assert!(ghost.has_auth);
    assert!(ghost.has_config);
    assert!(ghost.has_backups);
    // 6 + auth 17 + config 7 + backups 6
    assert_eq!(ghost.size_bytes, 6 + 17 + 7 + 6);

    // 单类清理：重置配置只删配置文件
    let freed = clear_config(&root, &PluginId::parse("local.ghost")?)?;
    assert_eq!(freed, 7);
    assert!(
        !root
            .join(".cogx")
            .join("config")
            .join("local.ghost.json")
            .exists()
    );
    assert!(
        root.join(".cogx")
            .join("storage")
            .join("local.ghost")
            .exists()
    );

    // 删除数据只删存储目录
    let freed = clear_storage(&root, &PluginId::parse("local.ghost")?)?;
    assert_eq!(freed, 6);
    assert!(
        !root
            .join(".cogx")
            .join("storage")
            .join("local.ghost")
            .exists()
    );

    // 清除授权与备份
    assert!(clear_auth(&root, &PluginId::parse("local.ghost")?)? > 0);
    assert!(
        !root
            .join(".cogx")
            .join("auth")
            .join("local.ghost.json")
            .exists()
    );
    assert_eq!(clear_backups(&root, &PluginId::parse("local.ghost")?)?, 6);
    assert!(
        !root
            .join(".cogx")
            .join("backups")
            .join("plugins")
            .join("local.ghost")
            .exists()
    );

    // 重复清理不存在目标返回 0
    assert_eq!(clear_storage(&root, &PluginId::parse("local.ghost")?)?, 0);

    // 一键清理：再放两份残留，一键删掉且保留收藏插件数据
    write_residual(&root, "storage", "local.orphan/data.bin", b"abc")?;
    write_residual(&root, "config", "local.orphan.json", b"{}")?;
    let entries = scan_residuals(&root, &favorited, &installed)?;
    let outcome = cleanup_all_residuals(&root, &entries)?;
    assert_eq!(outcome.plugin_count, 1);
    assert!(outcome.freed_bytes >= 5);
    assert!(
        !root
            .join(".cogx")
            .join("storage")
            .join("local.orphan")
            .exists()
    );
    assert!(
        !root
            .join(".cogx")
            .join("config")
            .join("local.orphan.json")
            .exists()
    );
    assert!(
        root.join(".cogx")
            .join("storage")
            .join("local.keep")
            .exists()
    );
    assert!(scan_residuals(&root, &favorited, &installed)?.is_empty());

    // 校验结果结构体字段可读
    let empty = ResidualCleanupOutcome {
        freed_bytes: 0,
        plugin_count: 0,
    };
    assert_eq!(empty.freed_bytes, 0);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：有源码但未收藏的插件仍作为残留列出，并标记 has_code。
#[test]
fn marks_residual_plugin_with_installed_code() -> anyhow::Result<()> {
    let root = create_temp_root("residual-installed")?;
    write_residual(&root, "storage", "local.alpha/count", b"1")?;
    let favorited: BTreeSet<PluginId> = BTreeSet::new();
    let mut installed: BTreeSet<PluginId> = BTreeSet::new();
    installed.insert(PluginId::parse("local.alpha")?);
    let entries = scan_residuals(&root, &favorited, &installed)?;
    assert_eq!(entries.len(), 1);
    assert!(entries[0].has_code);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
