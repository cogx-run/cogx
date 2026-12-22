// 插件克隆单元测试：覆盖追号、源码复制、可选数据复制、冲突避让、内置拒绝与失败清理。

use cogx_fs as fs;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;

use super::clone_plugin;

// 写入测试文件，自动创建父目录。
fn write_file(path: &Path, content: &str) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

// 构造只含指定插件名的占用集合。
fn taken_names(names: &[&str]) -> BTreeSet<String> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for name in names {
        taken.insert((*name).to_string());
    }
    taken
}

// 在临时根下写入一个含子目录的插件源码目录，返回源码目录路径。
fn write_source_plugin(root: &Path, index_html: &str) -> anyhow::Result<PathBuf> {
    let source = root.join("source-plugin");
    write_file(&source.join("index.html"), index_html)?;
    write_file(&source.join("assets").join("app.js"), "console.log('ok');")?;
    Ok(source)
}

// 覆盖：首次克隆自动追 -1，源码与嵌套文件完整复制，再次克隆继续追 -2。
#[test]
fn clones_source_tree_with_numeric_suffixes() -> anyhow::Result<()> {
    let root = create_temp_root("clone-basic")?;
    let plugins_root = root.join("plugins");
    let storage_root = root.join("storage");
    let source = write_source_plugin(&root, "<html>demo</html>")?;
    let source_id = PluginId::parse("local.demo")?;
    let taken = taken_names(&["demo"]);

    let first = clone_plugin(
        &source_id,
        &source,
        &plugins_root,
        &storage_root,
        &taken,
        false,
    )?;
    assert_eq!(first.plugin_name.as_str(), "demo-1");
    assert_eq!(first.directory, plugins_root.join("demo-1"));
    assert_eq!(
        fs::read_to_string(first.directory.join("index.html"))?,
        "<html>demo</html>"
    );
    assert_eq!(
        fs::read_to_string(first.directory.join("assets").join("app.js"))?,
        "console.log('ok');"
    );
    assert!(first.storage_directory.is_none());

    let mut next_taken = taken;
    next_taken.insert(first.plugin_name.as_str().to_string());
    let second = clone_plugin(
        &source_id,
        &source,
        &plugins_root,
        &storage_root,
        &next_taken,
        false,
    )?;
    assert_eq!(second.plugin_name.as_str(), "demo-2");
    assert!(second.directory.join("index.html").is_file());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：工作区源码目录里已有同名目录、或 storage 里已有同名 local 数据目录时都会跳过。
#[test]
fn clone_avoids_existing_plugin_and_storage_directories() -> anyhow::Result<()> {
    let root = create_temp_root("clone-occupied")?;
    let plugins_root = root.join("plugins");
    let storage_root = root.join("storage");
    let source = write_source_plugin(&root, "<html>demo</html>")?;
    let source_id = PluginId::parse("local.demo")?;
    // 源码目录里已有 demo-1，storage 里已有 local.demo-1 与 local.demo-2 的残留数据
    fs::create_dir_all(plugins_root.join("demo-1"))?;
    write_file(&storage_root.join("local.demo-1").join("data.json"), "{}")?;
    write_file(&storage_root.join("local.demo-2").join("data.json"), "{}")?;

    let cloned = clone_plugin(
        &source_id,
        &source,
        &plugins_root,
        &storage_root,
        &taken_names(&["demo"]),
        false,
    )?;
    assert_eq!(cloned.plugin_name.as_str(), "demo-3");
    assert!(cloned.directory.join("index.html").is_file());
    assert!(cloned.storage_directory.is_none());
    assert!(!storage_root.join("local.demo-3").exists());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：默认不复制存储数据；显式开启时复制到新标识目录，原数据保持不变。
#[test]
fn copies_storage_only_when_requested() -> anyhow::Result<()> {
    let root = create_temp_root("clone-data")?;
    let plugins_root = root.join("plugins");
    let storage_root = root.join("storage");
    let source = write_source_plugin(&root, "<html>demo</html>")?;
    let source_id = PluginId::parse("local.demo")?;
    let original_storage = storage_root.join("local.demo");
    write_file(&original_storage.join("notes").join("a.txt"), "hello")?;

    let without_data = clone_plugin(
        &source_id,
        &source,
        &plugins_root,
        &storage_root,
        &taken_names(&["demo"]),
        false,
    )?;
    assert_eq!(without_data.plugin_name.as_str(), "demo-1");
    assert!(without_data.storage_directory.is_none());
    assert!(!storage_root.join("local.demo-1").exists());

    let with_data = clone_plugin(
        &source_id,
        &source,
        &plugins_root,
        &storage_root,
        &taken_names(&["demo", "demo-1"]),
        true,
    )?;
    assert_eq!(with_data.plugin_name.as_str(), "demo-2");
    let target_storage = storage_root.join("local.demo-2");
    assert_eq!(
        with_data.storage_directory.as_deref(),
        Some(target_storage.as_path())
    );
    assert_eq!(
        fs::read_to_string(target_storage.join("notes").join("a.txt"))?,
        "hello"
    );
    // 原插件数据保持不变
    assert_eq!(
        fs::read_to_string(original_storage.join("notes").join("a.txt"))?,
        "hello"
    );

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：原插件没有数据目录时，勾选连同数据复制也不会创建空目录。
#[test]
fn missing_source_storage_creates_no_directory() -> anyhow::Result<()> {
    let root = create_temp_root("clone-empty-data")?;
    let plugins_root = root.join("plugins");
    let storage_root = root.join("storage");
    let source = write_source_plugin(&root, "<html>demo</html>")?;
    let source_id = PluginId::parse("local.demo")?;

    let cloned = clone_plugin(
        &source_id,
        &source,
        &plugins_root,
        &storage_root,
        &taken_names(&["demo"]),
        true,
    )?;
    assert_eq!(cloned.plugin_name.as_str(), "demo-1");
    assert!(cloned.storage_directory.is_none());
    assert!(!storage_root.join("local.demo-1").exists());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：内置插件来源直接拒绝克隆，且不产生目标目录。
#[test]
fn rejects_built_in_source() -> anyhow::Result<()> {
    let root = create_temp_root("clone-built-in")?;
    let plugins_root = root.join("plugins");
    let storage_root = root.join("storage");
    let source = write_source_plugin(&root, "<html>clock</html>")?;
    let source_id = PluginId::parse("built-in.clock")?;

    let result = clone_plugin(
        &source_id,
        &source,
        &plugins_root,
        &storage_root,
        &taken_names(&["clock"]),
        false,
    );
    let error = match result {
        Ok(_) => anyhow::bail!("built-in clone should fail"),
        Err(error) => error,
    };
    assert_eq!(error_code(&error), Some(ErrorCode::NotSupported));
    assert!(!plugins_root.exists());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：源目录缺失或不是真实目录时报错，不留下半成品。
#[test]
fn rejects_missing_or_invalid_source_directory() -> anyhow::Result<()> {
    let root = create_temp_root("clone-invalid-source")?;
    let plugins_root = root.join("plugins");
    let storage_root = root.join("storage");
    let source_id = PluginId::parse("local.demo")?;
    let missing = root.join("missing");

    let missing_result = clone_plugin(
        &source_id,
        &missing,
        &plugins_root,
        &storage_root,
        &taken_names(&["demo"]),
        false,
    );
    assert!(missing_result.is_err());

    let file_source = root.join("plain.html");
    write_file(&file_source, "<html>not a directory</html>")?;
    let file_result = clone_plugin(
        &source_id,
        &file_source,
        &plugins_root,
        &storage_root,
        &taken_names(&["demo"]),
        false,
    );
    assert!(file_result.is_err());
    assert!(!plugins_root.join("demo-1").exists());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：源目录含符号链接时复制失败并清理已创建的目标目录。
#[cfg(unix)]
#[test]
fn symlink_in_source_rolls_back_target_directory() -> anyhow::Result<()> {
    let root = create_temp_root("clone-symlink")?;
    let plugins_root = root.join("plugins");
    let storage_root = root.join("storage");
    let source = write_source_plugin(&root, "<html>demo</html>")?;
    let outside = root.join("outside.txt");
    write_file(&outside, "secret")?;
    std::os::unix::fs::symlink(&outside, source.join("link.txt"))?;
    let source_id = PluginId::parse("local.demo")?;

    let result = clone_plugin(
        &source_id,
        &source,
        &plugins_root,
        &storage_root,
        &taken_names(&["demo"]),
        false,
    );
    assert!(result.is_err());
    assert!(!plugins_root.join("demo-1").exists());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}
