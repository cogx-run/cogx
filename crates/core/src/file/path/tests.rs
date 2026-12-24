// 路径校验与符号链接边界解析的单元测试。

use super::MAX_RELATIVE_PATH_LEN;
use super::decode_static_path;
use super::is_file_within_root;
use super::is_hidden_name;
use super::is_reserved_windows_name;
use super::join_relative_path;
use super::resolve_api_path;
use super::resolve_within_root;
use super::validate_relative_path;
use crate::contract::ErrorCode;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

// 覆盖：合法路径原样通过，空段/越界/点文件/保留名/非法字符/超长全部拒绝。
#[test]
fn validates_and_rejects_relative_paths() -> anyhow::Result<()> {
    let valid = [
        "count",
        "saves/slot1",
        "notes/体检报告-2026.md",
        "a b.txt",
        "readme.md",
        "console",
        "com10",
        "lpt0",
        "notes/a.b",
    ];
    for value in valid {
        assert_eq!(validate_relative_path(value)?, value);
    }
    let max_len = "a".repeat(MAX_RELATIVE_PATH_LEN);
    assert!(validate_relative_path(&max_len).is_ok());

    let invalid = [
        "",
        "/abs",
        "../outside",
        "a/../b",
        "a/./b",
        "a//b",
        "./a",
        "..",
        ".",
        "a\\b",
        "C:file",
        "dir/file:name",
        ".git/config",
        "notes/.env",
        ".hidden",
        "con",
        "CON",
        "Con.txt",
        "prn",
        "aux",
        "nul",
        "com1",
        "COM9.log",
        "lpt1",
        "foo/LPT9.txt",
        "a<b",
        "a>b",
        "a\"b",
        "a|b",
        "a?b",
        "a*b",
        "trailing ",
        "trailing.",
        "dir /file",
        "dir./file",
        "nul_char\u{0000}",
        "line\nbreak",
        "del\u{007f}",
    ];
    for value in invalid {
        assert!(
            validate_relative_path(value).is_err(),
            "should reject {value:?}"
        );
    }
    let too_long = "a".repeat(MAX_RELATIVE_PATH_LEN + 1);
    let error = validate_relative_path(&too_long);
    assert!(error.is_err());
    if let Err(failure) = error {
        assert_eq!(error_code(&failure), Some(ErrorCode::InvalidArgument));
    }
    Ok(())
}

// 覆盖：点文件判定与 Windows 保留设备名匹配（含大小写与扩展名）。
#[test]
fn detects_hidden_and_reserved_names() {
    assert!(is_hidden_name(".git"));
    assert!(is_hidden_name("."));
    assert!(!is_hidden_name("a.b"));
    assert!(!is_hidden_name("env"));

    let reserved = [
        "con",
        "CON",
        "con.txt",
        "Nul.tar.gz",
        "aux",
        "prn",
        "com1",
        "COM9",
        "lpt1",
        "LPT9.txt",
    ];
    for value in reserved {
        assert!(is_reserved_windows_name(value), "should reserve {value}");
    }
    let allowed = ["console", "com0", "com10", "lpt0", "nul-dev", "my.con"];
    for value in allowed {
        assert!(!is_reserved_windows_name(value), "should allow {value}");
    }
}

// 覆盖：根内路径正常解析，越界、软链逃逸、坏链与循环链都被拒。
#[test]
fn resolves_paths_inside_root_and_blocks_traversal() -> anyhow::Result<()> {
    let root = create_temp_root("file-resolve")?;
    let base = root.join("base");
    let outside = root.join("outside");
    fs::create_dir_all(base.join("dir"))?;
    fs::create_dir_all(&outside)?;
    fs::write(base.join("ok.txt"), "ok")?;
    fs::write(base.join("dir").join("inside.txt"), "inside")?;
    fs::write(outside.join("secret.txt"), "secret")?;
    let canonical_base = fs::canonicalize(&base)?;

    let resolved = resolve_within_root(&base, "ok.txt")?;
    assert_eq!(resolved, canonical_base.join("ok.txt"));
    let missing = resolve_within_root(&base, "new/file.txt")?;
    assert_eq!(missing, canonical_base.join("new").join("file.txt"));

    let rejected = [
        "",
        "/etc/passwd",
        "../outside/secret.txt",
        "dir/../../outside/secret.txt",
        "a\\b",
        ".",
        "..",
        "a//b",
        "a/./b",
        "ok.txt/child",
    ];
    for value in rejected {
        let result = resolve_within_root(&base, value);
        assert!(result.is_err(), "should reject {value:?}");
    }

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.join("secret.txt"), base.join("escape.txt"))?;
        std::os::unix::fs::symlink(&outside, base.join("escape-dir"))?;
        std::os::unix::fs::symlink(base.join("ok.txt"), base.join("inside-link.txt"))?;
        std::os::unix::fs::symlink(base.join("missing-target.txt"), base.join("dangling.txt"))?;
        std::os::unix::fs::symlink(base.join("loop-b"), base.join("loop-a"))?;
        std::os::unix::fs::symlink(base.join("loop-a"), base.join("loop-b"))?;

        assert!(resolve_within_root(&base, "escape.txt").is_err());
        assert!(resolve_within_root(&base, "escape-dir/secret.txt").is_err());
        assert!(!is_file_within_root(&base, "escape.txt"));
        assert!(resolve_within_root(&base, "dangling.txt").is_err());
        assert!(resolve_within_root(&base, "loop-a").is_err());
        let inside = resolve_within_root(&base, "inside-link.txt")?;
        assert_eq!(inside, canonical_base.join("ok.txt"));
        assert!(is_file_within_root(&base, "inside-link.txt"));
    }

    assert!(is_file_within_root(&base, "ok.txt"));
    assert!(is_file_within_root(&base, "dir/inside.txt"));
    assert!(!is_file_within_root(&base, "dir"));
    assert!(!is_file_within_root(&base, "missing.txt"));
    assert!(!is_file_within_root(&base, "../outside/secret.txt"));

    let api_path = resolve_api_path(&base, "notes/todo.md")?;
    assert_eq!(api_path, canonical_base.join("notes").join("todo.md"));
    assert!(resolve_api_path(&base, ".git/config").is_err());
    assert!(resolve_api_path(&base, "con").is_err());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：相对路径逐段拼接到根下，空段被忽略，不改变根前缀。
#[test]
fn joins_relative_path_segments() {
    let base = Path::new("/tmp/root");
    assert_eq!(
        join_relative_path(base, "notes/todo.md"),
        PathBuf::from("/tmp/root/notes/todo.md")
    );
    assert_eq!(
        join_relative_path(base, "a//b/c"),
        PathBuf::from("/tmp/root/a/b/c")
    );
    assert_eq!(join_relative_path(base, ""), PathBuf::from("/tmp/root"));
}

// 覆盖：合法静态路径百分号解码，根路径映射为 index.html。
#[test]
fn static_path_decodes_valid_paths_and_maps_root() {
    assert_eq!(decode_static_path("/").as_deref(), Some("index.html"));
    assert_eq!(
        decode_static_path("/assets/a%20b.js").as_deref(),
        Some("assets/a b.js")
    );
    assert_eq!(
        decode_static_path("/about.html").as_deref(),
        Some("about.html")
    );
}

// 覆盖：越界、目录、点段、反斜杠、保留段与非根路径全部拒绝。
#[test]
fn static_path_rejects_traversal_reserved_and_directory_paths() {
    let rejected = [
        "/../secret.txt",
        "/assets/../secret.txt",
        "/%2e%2e/secret.txt",
        "/assets/",
        "/__plugin_api/inject.js",
        "/__plugin_api/secret.txt",
        "/sub/__plugin_api/x",
        "/a\\b",
        "/a//b",
        "/./index.html",
        "index.html",
    ];
    for value in rejected {
        assert!(decode_static_path(value).is_none(), "should reject {value}");
    }
}
