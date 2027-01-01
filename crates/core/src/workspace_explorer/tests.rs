use super::MAX_PREVIEW_FILE_BYTES;
use super::create_workspace_file;
use super::list_workspace_entries;
use super::read_workspace_preview;
use super::search_workspace_files;
use super::unsupported_workspace_preview;
use crate::contract::ErrorCode;
use crate::contract::WorkspaceFilePreviewKind;
use crate::contract::WorkspaceFileSearchKind;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use cogx_fs as fs;

// 覆盖：列目录不隐藏点开头目录、越界路径拒绝，文本/图片/二进制预览分类正确。
#[test]
fn lists_dot_directories_and_previews_files() -> anyhow::Result<()> {
    let root = create_temp_root("explorer-list")?;
    fs::create_dir_all(root.join(".hidden"))?;
    fs::write(root.join("readme.md"), "hello")?;
    fs::write(root.join("a.txt"), "text")?;
    fs::write(root.join("pixel.png"), [0x89u8, 0x50, 0x4e, 0x47])?;
    fs::write(root.join("blob.bin"), [0xffu8, 0xfe])?;
    fs::write(root.join("page.html"), "<h1>hi</h1>")?;

    let listed = list_workspace_entries(&root, "")?;
    assert!(!listed.truncated);
    assert_eq!(listed.items[0].name, ".hidden");
    assert!(listed.items[0].is_directory);
    assert_eq!(listed.items[1].name, "a.txt");

    let hidden = list_workspace_entries(&root, ".hidden")?;
    assert!(hidden.items.is_empty());
    assert!(list_workspace_entries(&root, "../escape").is_err());

    let text = read_workspace_preview(&root, "a.txt")?;
    assert_eq!(text.kind, WorkspaceFilePreviewKind::Text);
    assert_eq!(text.content, "text");
    let image = read_workspace_preview(&root, "pixel.png")?;
    assert_eq!(image.kind, WorkspaceFilePreviewKind::Image);
    assert!(image.content.starts_with("data:image/png;base64,"));
    let binary = read_workspace_preview(&root, "blob.bin")?;
    assert_eq!(binary.kind, WorkspaceFilePreviewKind::Unsupported);
    assert!(binary.content.is_empty());
    let html = read_workspace_preview(&root, "page.html")?;
    assert_eq!(html.kind, WorkspaceFilePreviewKind::Html);
    assert_eq!(html.content, "<h1>hi</h1>");

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：关闭预览时只校验文件与大小并返回占位，不读取内容。
#[test]
fn unsupported_preview_validates_without_reading() -> anyhow::Result<()> {
    let root = create_temp_root("explorer-unsupported")?;
    fs::write(root.join("big.txt"), "content")?;
    fs::create_dir_all(root.join("dir"))?;
    let preview = unsupported_workspace_preview(&root, "big.txt")?;
    assert_eq!(preview.kind, WorkspaceFilePreviewKind::Unsupported);
    assert!(preview.content.is_empty());
    assert_eq!(preview.size, 7);
    assert!(unsupported_workspace_preview(&root, "dir").is_err());
    assert!(unsupported_workspace_preview(&root, "missing.txt").is_err());
    assert!(unsupported_workspace_preview(&root, "../escape").is_err());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：目录在前按名称排序；超大文件、非 UTF-8 文本返回占位；目录读取与非法路径报错。
#[test]
fn handles_oversized_binary_and_invalid_paths() -> anyhow::Result<()> {
    let root = create_temp_root("explorer-limits")?;
    fs::create_dir_all(root.join("dir"))?;
    fs::create_dir_all(root.join("zeta"))?;
    let big = vec![b'a'; (MAX_PREVIEW_FILE_BYTES + 1) as usize];
    fs::write(root.join("big.txt"), &big)?;
    fs::write(root.join("bad.bin"), [0xffu8, 0xfe])?;
    fs::write(root.join("a.txt"), "a")?;
    fs::write(root.join("b.txt"), "b")?;

    let listed = list_workspace_entries(&root, "")?;
    let names: Vec<String> = listed
        .items
        .iter()
        .map(|entry| entry.name.clone())
        .collect();
    assert_eq!(
        names,
        vec!["dir", "zeta", "a.txt", "b.txt", "bad.bin", "big.txt"]
    );

    let oversized = read_workspace_preview(&root, "big.txt")?;
    assert_eq!(oversized.kind, WorkspaceFilePreviewKind::Unsupported);
    assert!(oversized.content.is_empty());
    assert_eq!(oversized.size, MAX_PREVIEW_FILE_BYTES + 1);

    let invalid_utf8 = read_workspace_preview(&root, "bad.bin")?;
    assert_eq!(invalid_utf8.kind, WorkspaceFilePreviewKind::Unsupported);

    assert!(read_workspace_preview(&root, "dir").is_err());
    assert!(read_workspace_preview(&root, "../escape").is_err());
    assert!(read_workspace_preview(&root, "/etc/passwd").is_err());
    assert!(list_workspace_entries(&root, "/etc").is_err());
    assert!(list_workspace_entries(&root, "a//b").is_err());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：搜索同时匹配文件名与文本内容，跳过 `.cogx` 内部目录，并按数量上限截断。
#[test]
fn searches_file_names_and_contents() -> anyhow::Result<()> {
    let root = create_temp_root("explorer-search")?;
    fs::create_dir_all(root.join(".cogx").join("plugins"))?;
    fs::create_dir_all(root.join("sub"))?;
    fs::write(
        root.join(".cogx").join("plugins").join("hidden.txt"),
        "CogX",
    )?;
    fs::write(root.join("readme.md"), "hello CogX world")?;
    fs::write(root.join("notes.txt"), "nothing here")?;
    fs::write(root.join("sub").join("alpha.md"), "line one\nCogX line two")?;

    let found = search_workspace_files(&root, "cogx", None)?;
    assert!(!found.truncated);
    assert_eq!(found.items.len(), 2);
    assert_eq!(found.items[0].path, "readme.md");
    assert_eq!(found.items[0].kind, WorkspaceFileSearchKind::Content);
    assert_eq!(found.items[0].line, Some(1));
    assert_eq!(found.items[0].snippet, "hello CogX world");
    assert_eq!(found.items[1].path, "sub/alpha.md");
    assert_eq!(found.items[1].line, Some(2));

    let by_name = search_workspace_files(&root, "ALPHA", None)?;
    assert_eq!(by_name.items.len(), 1);
    assert_eq!(by_name.items[0].kind, WorkspaceFileSearchKind::Name);
    assert_eq!(by_name.items[0].line, None);

    let limited = search_workspace_files(&root, "cogx", Some(1))?;
    assert_eq!(limited.items.len(), 1);
    assert!(limited.truncated);

    let empty = search_workspace_files(&root, "   ", None)?;
    assert!(empty.items.is_empty());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：列目录跳过符号链接，避免通过链接越界访问。
#[cfg(unix)]
#[test]
fn skips_symlinks_in_listing() -> anyhow::Result<()> {
    let root = create_temp_root("explorer-symlink")?;
    fs::write(root.join("a.txt"), "a")?;
    std::os::unix::fs::symlink(root.join("a.txt"), root.join("link.txt"))?;
    let listed = list_workspace_entries(&root, "")?;
    let names: Vec<String> = listed
        .items
        .iter()
        .map(|entry| entry.name.clone())
        .collect();
    assert_eq!(names, vec!["a.txt".to_string()]);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：在根目录与子目录新建带后缀的空文件，点开头文件名也允许，返回完整条目。
#[test]
fn creates_empty_files_in_root_and_nested_directory() -> anyhow::Result<()> {
    let root = create_temp_root("explorer-create")?;
    fs::create_dir_all(root.join("notes"))?;

    let root_file = create_workspace_file(&root, "todo.md")?;
    assert_eq!(root_file.path, "todo.md");
    assert_eq!(root_file.name, "todo.md");
    assert!(!root_file.is_directory);
    assert_eq!(root_file.size, Some(0));
    assert!(root_file.modified.is_some());
    assert_eq!(fs::read(root.join("todo.md"))?, Vec::<u8>::new());

    let nested = create_workspace_file(&root, "notes/config.json")?;
    assert_eq!(nested.path, "notes/config.json");
    assert_eq!(nested.name, "config.json");
    assert!(root.join("notes").join("config.json").is_file());

    let dot_file = create_workspace_file(&root, "notes/.env")?;
    assert_eq!(dot_file.name, ".env");
    assert!(root.join("notes").join(".env").is_file());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：重名文件、已存在目录、缺失父目录与越界/非法路径均被拒绝，且不会误建父目录。
#[test]
fn rejects_existing_missing_parent_and_invalid_paths() -> anyhow::Result<()> {
    let root = create_temp_root("explorer-create-reject")?;
    fs::write(root.join("exists.txt"), "keep")?;
    fs::create_dir_all(root.join("dir"))?;

    let existing = create_workspace_file(&root, "exists.txt").unwrap_err();
    assert_eq!(error_code(&existing), Some(ErrorCode::InvalidArgument));
    assert_eq!(fs::read_to_string(root.join("exists.txt"))?, "keep");

    let existing_dir = create_workspace_file(&root, "dir").unwrap_err();
    assert_eq!(error_code(&existing_dir), Some(ErrorCode::InvalidArgument));

    let missing_parent = create_workspace_file(&root, "missing/a.txt").unwrap_err();
    assert_eq!(error_code(&missing_parent), Some(ErrorCode::NotFound));
    assert!(!root.join("missing").exists());

    let file_as_parent = create_workspace_file(&root, "exists.txt/child.txt").unwrap_err();
    assert_eq!(
        error_code(&file_as_parent),
        Some(ErrorCode::InvalidArgument)
    );

    for invalid in ["", "../escape.txt", "/abs.txt", "dir//a.txt", "dir/", "a."] {
        let error = create_workspace_file(&root, invalid).unwrap_err();
        assert_eq!(
            error_code(&error),
            Some(ErrorCode::InvalidArgument),
            "path should be rejected: {invalid}"
        );
    }

    let _ = fs::remove_dir_all(&root);
    Ok(())
}
