// 本模块单元测试：覆盖参数模板、能力推断、路径哈希与清单解析。

use super::build_launch_args;
#[cfg(target_os = "macos")]
use super::build_template_args;
use super::clean_icon;
use super::infer_capabilities;
use super::normalize_target_key;
use super::parse::split_command_line;
use super::parse_acf_value;
use super::parse_desktop_entry;
use super::parse_vdf_paths;
use super::stable_hash;
use std::path::Path;

// 覆盖：参数模板支持引号与 `{path}` 占位符，缺省占位符时追加路径。
#[test]
fn builds_launch_args_from_template() {
    let path = Path::new("/tmp/a b.html");
    assert_eq!(
        build_launch_args("", path),
        vec!["/tmp/a b.html".to_string()]
    );
    assert_eq!(
        build_launch_args("--new-window \"{path}\"", path),
        vec!["--new-window".to_string(), "/tmp/a b.html".to_string()]
    );
    assert_eq!(
        build_launch_args("--flag", path),
        vec!["--flag".to_string(), "/tmp/a b.html".to_string()]
    );
    assert_eq!(
        split_command_line("a \"b c\" d"),
        vec!["a".to_string(), "b c".to_string(), "d".to_string()]
    );
}

// 覆盖：macOS 应用包参数模板只替换 {path} 占位符，不自动追加路径。
#[cfg(target_os = "macos")]
#[test]
fn builds_macos_template_args_without_appending_path() {
    let path = Path::new("/tmp/a b.html");
    assert_eq!(
        build_template_args("--new-window", path),
        vec!["--new-window".to_string()]
    );
    assert_eq!(
        build_template_args("--new-window \"{path}\"", path),
        vec!["--new-window".to_string(), "/tmp/a b.html".to_string()]
    );
}

// 覆盖：能力推断按应用名与路径关键词返回目录与文件后缀。
#[test]
fn infers_capabilities_by_keywords() {
    let (directory, files) = infer_capabilities("Visual Studio Code", "code.exe");
    assert!(directory);
    assert_eq!(files, vec!["*".to_string()]);
    let (directory, files) = infer_capabilities("Google Chrome", "chrome.exe");
    assert!(!directory);
    assert_eq!(files, vec!["*".to_string()]);
    let (directory, files) = infer_capabilities("文件资源管理器", "explorer.exe");
    assert!(directory);
    assert!(files.is_empty());
    let (directory, files) = infer_capabilities("Unknown App", "unknown.exe");
    assert!(!directory);
    assert!(files.is_empty());
}

// 覆盖：目标比较键归一化大小写与斜杠，哈希稳定且图标文本去掉序号。
#[test]
fn normalizes_keys_hashes_and_icons() {
    assert_eq!(
        normalize_target_key("C:\\Program Files\\App\\"),
        "c:/program files/app"
    );
    assert_eq!(stable_hash("abc"), stable_hash("abc"));
    assert_ne!(stable_hash("abc"), stable_hash("abd"));
    assert_eq!(
        clean_icon("\"C:\\x\\app.exe\",0"),
        Some("C:\\x\\app.exe".to_string())
    );
    assert_eq!(clean_icon("   "), None);
}

// 覆盖：VDF 路径、ACF 键值与桌面入口解析。
#[test]
fn parses_vdf_acf_and_desktop_entries() {
    let vdf = "\"libraryfolders\"\n{\n \"0\"\n {\n \"path\" \"C:\\\\Steam\"\n }\n \"1\"\n {\n \"path\" \"D:\\\\Games\\\\Steam\"\n }\n}";
    assert_eq!(
        parse_vdf_paths(vdf),
        vec!["C:\\Steam".to_string(), "D:\\Games\\Steam".to_string()]
    );
    let acf = "\"AppState\"\n{\n \"name\" \"Demo Game\"\n \"installdir\" \"DemoGame\"\n}";
    assert_eq!(parse_acf_value(acf, "name"), Some("Demo Game".to_string()));
    assert_eq!(
        parse_acf_value(acf, "installdir"),
        Some("DemoGame".to_string())
    );
    let desktop = "[Desktop Entry]\nName=Demo Editor\nExec=demo --open %F\nIcon=demo\n";
    let entry = parse_desktop_entry(desktop);
    match entry {
        Some(entry) => {
            assert_eq!(entry.name, "Demo Editor");
            assert_eq!(entry.exec, "demo");
            assert_eq!(entry.args, "--open");
        }
        None => panic!("desktop entry should parse"),
    }
    assert!(
        parse_desktop_entry("[Desktop Entry]\nName=Hidden\nExec=x\nNoDisplay=true\n").is_none()
    );
}

// 覆盖：桌面入口只解析 [Desktop Entry] 分组，忽略动作分组与非应用类型，并按规范处理 Exec 引号、字段代码与 env 前缀。
#[test]
fn parses_desktop_entry_groups_quotes_and_field_codes() {
    let desktop = "[Desktop Entry]\nType=Application\nName=Demo\nExec=env FOO=1 /usr/bin/demo --flag %U %%\nIcon=demo\n\n[Desktop Action new]\nName=New\nExec=/bin/other\n";
    let entry = parse_desktop_entry(desktop);
    match entry {
        Some(entry) => {
            assert_eq!(entry.name, "Demo");
            assert_eq!(entry.exec, "/usr/bin/demo");
            assert_eq!(entry.args, "--flag %");
        }
        None => panic!("desktop entry should parse"),
    }
    assert!(parse_desktop_entry("[Desktop Entry]\nType=Link\nName=Link\nExec=x\n").is_none());
    let quoted = "[Desktop Entry]\nName=Quoted\\sApp\nExec=\"my app\" \"a b\" \"x\\\"y\"\n";
    match parse_desktop_entry(quoted) {
        Some(entry) => {
            assert_eq!(entry.name, "Quoted App");
            assert_eq!(entry.exec, "my app");
            assert_eq!(entry.args, "a b x\"y");
        }
        None => panic!("quoted desktop entry should parse"),
    }
}

// 覆盖：Linux 桌面入口的 OnlyShowIn / NotShowIn 过滤按 XDG_CURRENT_DESKTOP 冒号列表判断。
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn filters_desktop_entries_by_current_desktop() {
    use super::desktop_entry_visible;
    use super::parse_desktop_control;

    let text = "[Desktop Entry]\nName=Demo\nExec=demo\nOnlyShowIn=GNOME;KDE;\n";
    let control = parse_desktop_control(text);
    assert!(desktop_entry_visible(&control, "ubuntu:GNOME"));
    assert!(!desktop_entry_visible(&control, "XFCE"));
    assert!(desktop_entry_visible(&control, ""));
    let hidden_text = "[Desktop Entry]\nName=Demo\nExec=demo\nNotShowIn=GNOME;\n";
    let hidden_control = parse_desktop_control(hidden_text);
    assert!(!desktop_entry_visible(&hidden_control, "GNOME"));
    assert!(desktop_entry_visible(&hidden_control, "KDE"));
}
