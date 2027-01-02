//! 数据管理磁盘统计：按插件汇总代码占用、存储占用与最近写入时间。

use std::path::Path;

use crate::contract::PluginId;
use crate::contract::SourceId;
use crate::file::directory_stats;
use crate::workspace::COGX_DIR_NAME;

/// 单个插件的磁盘占用统计。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PluginDiskStats {
    /// 插件代码目录占用字节数。
    pub code_bytes: u64,
    /// 插件存储目录占用字节数。
    pub data_bytes: u64,
    /// 存储目录最近一次写入时间（Unix 毫秒）。
    pub last_write_at: Option<i64>,
}

/// 统计单个插件的代码与数据占用。
///
/// `code_directory` 为已扫描到的代码目录；为空时按 `local` 插件默认目录 `.cogx/plugins/<插件名>` 统计。
pub fn scan_plugin_disk_stats(
    workspace_root: &Path,
    plugin_id: &PluginId,
    code_directory: Option<&Path>,
) -> anyhow::Result<PluginDiskStats> {
    let cogx_dir = workspace_root.join(COGX_DIR_NAME);
    let default_code_dir = cogx_dir
        .join("plugins")
        .join(plugin_id.plugin_name()?.as_str());
    let code_path = match code_directory {
        Some(value) => value,
        None => default_code_dir.as_path(),
    };
    let is_local = matches!(
        plugin_id.namespace()?,
        crate::contract::PluginNamespace::Source(source) if source == SourceId::local()
    );
    let code_bytes = if is_local || code_directory.is_some() {
        let (bytes, _) = directory_stats(code_path)?;
        bytes
    } else {
        0
    };
    let storage_dir = cogx_dir.join("storage").join(plugin_id.as_str());
    let (data_bytes, last_write_at) = directory_stats(&storage_dir)?;
    Ok(PluginDiskStats {
        code_bytes,
        data_bytes,
        last_write_at,
    })
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::scan_plugin_disk_stats;
    use crate::contract::PluginId;
    use crate::test_support::create_temp_root;
    use cogx_fs as fs;

    // 覆盖：按插件标识统计代码与存储目录，缺失时返回零。
    #[test]
    fn scans_code_and_storage_bytes() -> anyhow::Result<()> {
        let root = create_temp_root("data-stats")?;
        let plugin_id = PluginId::parse("local.alpha")?;
        let code_dir = root.join(".cogx").join("plugins").join("alpha");
        fs::create_dir_all(&code_dir)?;
        fs::write(code_dir.join("index.html"), b"<html></html>")?;
        let storage_dir = root.join(".cogx").join("storage").join("local.alpha");
        fs::create_dir_all(&storage_dir)?;
        fs::write(storage_dir.join("data.bin"), b"123456")?;

        let stats = scan_plugin_disk_stats(&root, &plugin_id, None)?;
        assert_eq!(stats.code_bytes, 13);
        assert_eq!(stats.data_bytes, 6);
        assert!(stats.last_write_at.is_some());

        let missing = PluginId::parse("local.missing")?;
        let empty = scan_plugin_disk_stats(&root, &missing, None)?;
        assert_eq!(empty.code_bytes, 0);
        assert_eq!(empty.data_bytes, 0);
        assert!(empty.last_write_at.is_none());

        // 开发者云身份插件同样按完整插件标识统计存储，不按来源猜测代码目录。
        let developer_plugin = PluginId::parse("cog-mo7.alpha")?;
        let developer_storage = root.join(".cogx").join("storage").join("cog-mo7.alpha");
        fs::create_dir_all(&developer_storage)?;
        fs::write(developer_storage.join("data.bin"), b"123456")?;
        let developer_stats = scan_plugin_disk_stats(&root, &developer_plugin, None)?;
        assert_eq!(developer_stats.code_bytes, 0);
        assert_eq!(developer_stats.data_bytes, 6);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
