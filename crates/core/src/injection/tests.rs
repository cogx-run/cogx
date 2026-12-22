// 注入包解析单元测试：通过 super 访问父模块私有实现。

use cogx_fs as fs;
use std::path::Path;

use super::ASSET_PLACEHOLDER_PREFIX;
use super::InjectRole;
use super::ScriptMode;
use super::load_inject_package;
use super::scan_inject_items;
use crate::test_support::create_temp_root;

// 写入一组文件到注入包目录，值以 `/` 结尾的键表示创建目录。
fn write_package(root: &Path, files: &[(&str, &str)]) -> anyhow::Result<()> {
    for (relative, content) in files {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, content)?;
    }
    Ok(())
}

// 按角色筛选文件，方便断言各类产物。
fn roles(package: &super::InjectPackage, role: InjectRole) -> Vec<&super::InjectFile> {
    package
        .files
        .iter()
        .filter(|file| file.role == role)
        .collect()
}

// 读取文件文本内容，供模板与样式断言。
fn text_of(file: &super::InjectFile) -> anyhow::Result<String> {
    Ok(String::from_utf8(file.bytes.clone())?)
}

// 覆盖：HTML/CSS/脚本/图片完整解析，模板保留占位地址，样式与脚本按规则排序。
#[test]
fn loads_package_with_styles_scripts_assets_and_template() -> anyhow::Result<()> {
    let root = create_temp_root("inject-full")?;
    write_package(
        &root,
        &[
            (
                "index.html",
                r#"<!DOCTYPE html><html><head>
                    <title>Demo</title>
                    <link rel="stylesheet" href="./navbar.css">
                    <style>.inline { background: url("./img/bg.png"); }</style>
                </head><body>
                    <div class="box"><img src="./img/logo.png" alt="logo"></div>
                    <script src="./navbar.js"></script>
                    <script>window.__inline = true;</script>
                </body></html>"#,
            ),
            ("navbar.css", ".root { background: url(./img/bg.png); }"),
            ("navbar.js", "ctx.host.dataset.ready = '1';"),
            ("img/bg.png", "BG"),
            ("img/logo.png", "LOGO"),
        ],
    )?;
    let package = load_inject_package("navbar", &root, ScriptMode::Host)?;
    let _ = fs::remove_dir_all(&root);

    assert_eq!(package.id, "navbar");
    assert!(!package.shadow);
    let template = roles(&package, InjectRole::Template);
    assert_eq!(template.len(), 1);
    let template_text = text_of(template[0])?;
    assert!(template_text.contains(&format!("{ASSET_PLACEHOLDER_PREFIX}img/logo.png")));
    assert!(!template_text.contains("<link"));
    assert!(!template_text.contains("<style"));
    assert!(!template_text.contains("<script"));

    let styles = roles(&package, InjectRole::Style);
    assert_eq!(styles.len(), 2);
    assert_eq!(styles[0].path, "navbar.css");
    assert!(text_of(styles[0])?.contains(&format!("{ASSET_PLACEHOLDER_PREFIX}img/bg.png")));
    assert_eq!(styles[1].path, "inline-style-1.css");
    assert!(text_of(styles[1])?.contains(&format!("{ASSET_PLACEHOLDER_PREFIX}img/bg.png")));

    let scripts = roles(&package, InjectRole::Script);
    assert_eq!(scripts.len(), 2);
    assert_eq!(scripts[0].path, "navbar.js");
    assert_eq!(scripts[0].script_mode, Some(ScriptMode::Host));
    assert_eq!(scripts[0].media_type, "text/javascript");
    assert!(scripts[1].path.starts_with("inline-script-"));
    assert_eq!(text_of(scripts[1])?, "window.__inline = true;");

    let assets = roles(&package, InjectRole::Asset);
    let asset_paths: Vec<&str> = assets.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(asset_paths, vec!["img/bg.png", "img/logo.png"]);
    assert_eq!(assets[0].media_type, "image/png");
    assert_eq!(assets[0].order, 0);
    assert_eq!(assets[0].bytes, b"BG");

    // 模板与样式先于脚本，脚本自身保持文档顺序
    let template_order = template[0].order;
    let style_orders: Vec<u32> = styles.iter().map(|file| file.order).collect();
    let script_orders: Vec<u32> = scripts.iter().map(|file| file.order).collect();
    assert!(template_order < style_orders[0]);
    assert!(style_orders[0] < style_orders[1]);
    assert!(style_orders[1] < script_orders[0]);
    assert!(script_orders[0] < script_orders[1]);
    Ok(())
}

// 覆盖：外部地址、锚点与 data URL 保留原样，不登记为本地资源。
#[test]
fn leaves_external_references_untouched() -> anyhow::Result<()> {
    let root = create_temp_root("inject-external")?;
    write_package(
        &root,
        &[(
            "index.html",
            r#"<html><head>
                <link rel="stylesheet" href="https://cdn.example.com/a.css">
                <style>.x { background: url(data:image/png;base64,AAAA); }</style>
            </head><body>
                <img src="https://example.com/logo.png">
                <img src="data:image/gif;base64,AAAA">
                <script src="https://example.com/app.js"></script>
            </body></html>"#,
        )],
    )?;
    let package = load_inject_package("theme", &root, ScriptMode::Host)?;
    let _ = fs::remove_dir_all(&root);

    let template = text_of(roles(&package, InjectRole::Template)[0])?;
    assert!(template.contains("https://example.com/logo.png"));
    assert!(template.contains("data:image/gif;base64,AAAA"));
    // 外链脚本保留在 body 模板中；head 里的外链样式不进入 body 模板
    assert!(template.contains("https://example.com/app.js"));
    assert!(!template.contains("https://cdn.example.com/a.css"));
    let style = text_of(roles(&package, InjectRole::Style)[0])?;
    assert!(style.contains("url(data:image/png;base64,AAAA)"));
    assert!(roles(&package, InjectRole::Asset).is_empty());
    Ok(())
}

// 覆盖：相对路径按 CSS 所在目录与包根解析，越界与缺失文件都报错。
#[test]
fn resolves_relative_paths_and_rejects_escape_or_missing() -> anyhow::Result<()> {
    let root = create_temp_root("inject-paths")?;
    write_package(
        &root,
        &[
            (
                "index.html",
                r#"<html><body>
                    <style>@import url("./theme/a.css"); .x { background: url(/img/bg.png); }</style>
                    <img src="./img/logo.png">
                </body></html>"#,
            ),
            ("img/bg.png", "BG"),
            ("img/logo.png", "LOGO"),
            ("theme/a.css", "CSS"),
        ],
    )?;
    let package = load_inject_package("theme", &root, ScriptMode::Page)?;
    let template = text_of(roles(&package, InjectRole::Template)[0])?;
    assert!(template.contains(&format!("{ASSET_PLACEHOLDER_PREFIX}img/logo.png")));
    let style = text_of(roles(&package, InjectRole::Style)[0])?;
    assert!(style.contains(&format!("{ASSET_PLACEHOLDER_PREFIX}theme/a.css")));
    assert!(style.contains(&format!("{ASSET_PLACEHOLDER_PREFIX}img/bg.png")));
    let assets = roles(&package, InjectRole::Asset);
    assert_eq!(assets.len(), 3);
    let _ = fs::remove_dir_all(&root);

    let escape_root = create_temp_root("inject-escape")?;
    write_package(
        &escape_root,
        &[(
            "index.html",
            r#"<html><body><img src="../outside.png"></body></html>"#,
        )],
    )?;
    assert!(load_inject_package("theme", &escape_root, ScriptMode::Host).is_err());
    let _ = fs::remove_dir_all(&escape_root);

    let missing_root = create_temp_root("inject-missing")?;
    write_package(
        &missing_root,
        &[(
            "index.html",
            r#"<html><body><script src="./missing.js"></script></body></html>"#,
        )],
    )?;
    assert!(load_inject_package("theme", &missing_root, ScriptMode::Host).is_err());
    let _ = fs::remove_dir_all(&missing_root);
    Ok(())
}

// 覆盖：CSS 子目录里的相对 ../ 按样式文件目录解析，脚本模式按参数记录。
#[test]
fn resolves_css_relative_urls_from_stylesheet_directory() -> anyhow::Result<()> {
    let root = create_temp_root("inject-css-dir")?;
    write_package(
        &root,
        &[
            (
                "index.html",
                r#"<html><head><link rel="stylesheet" href="./styles/app.css"></head><body></body></html>"#,
            ),
            (
                "styles/app.css",
                ".hero { background: url('../images/bg.png'); }",
            ),
            ("images/bg.png", "BG"),
        ],
    )?;
    let package = load_inject_package("theme", &root, ScriptMode::Page)?;
    let _ = fs::remove_dir_all(&root);

    let style = text_of(roles(&package, InjectRole::Style)[0])?;
    assert!(style.contains(&format!("{ASSET_PLACEHOLDER_PREFIX}images/bg.png")));
    let assets = roles(&package, InjectRole::Asset);
    assert_eq!(assets[0].path, "images/bg.png");
    Ok(())
}

// 覆盖：cogx-meta 配置脚本不进入模板，非脚本类型的内联脚本保留在模板中。
#[test]
fn skips_meta_script_and_keeps_non_javascript_scripts() -> anyhow::Result<()> {
    let root = create_temp_root("inject-meta")?;
    write_package(
        &root,
        &[(
            "index.html",
            r#"<html><head>
                <script id="cogx-meta" type="application/json">{"title":"Site"}</script>
            </head><body>
                <div id="app"></div>
                <script type="application/json" id="data">{"n":1}</script>
                <script>window.__page = 1;</script>
            </body></html>"#,
        )],
    )?;
    let package = load_inject_package("weblet-content", &root, ScriptMode::Page)?;
    let _ = fs::remove_dir_all(&root);

    let template = text_of(roles(&package, InjectRole::Template)[0])?;
    assert!(!template.contains("cogx-meta"));
    assert!(template.contains(r#"<script type="application/json" id="data">{"n":1}</script>"#));
    let scripts = roles(&package, InjectRole::Script);
    assert_eq!(scripts.len(), 1);
    assert_eq!(scripts[0].script_mode, Some(ScriptMode::Page));
    assert_eq!(text_of(scripts[0])?, "window.__page = 1;");
    Ok(())
}

// 覆盖：内置注入扫描只识别 `_inject*` 下的直接子目录，并按标识排序。
#[test]
fn scans_built_in_inject_items() -> anyhow::Result<()> {
    let root = create_temp_root("core-inject-scan")?;
    fs::create_dir_all(root.join("_inject").join("navbar"))?;
    fs::create_dir_all(root.join("_inject-theme").join("dark"))?;
    fs::create_dir_all(root.join("plain").join("nope"))?;
    let items = scan_inject_items(&root);
    let ids: Vec<&str> = items.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, vec!["dark", "navbar"]);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：入口 body 的 data-cogx-shadow="open" 开启包级 Shadow DOM 声明，其他值不启用。
#[test]
fn parses_shadow_declaration_from_body_attribute() -> anyhow::Result<()> {
    let root = create_temp_root("inject-shadow")?;
    write_package(
        &root,
        &[(
            "index.html",
            r#"<html><body data-cogx-shadow="open"><div class="box"></div></body></html>"#,
        )],
    )?;
    let package = load_inject_package("navbar", &root, ScriptMode::Host)?;
    assert!(package.shadow);
    let _ = fs::remove_dir_all(&root);

    let closed_root = create_temp_root("inject-shadow-closed")?;
    write_package(
        &closed_root,
        &[(
            "index.html",
            r#"<html><body data-cogx-shadow="closed"><div class="box"></div></body></html>"#,
        )],
    )?;
    let package = load_inject_package("navbar", &closed_root, ScriptMode::Host)?;
    assert!(!package.shadow);
    let _ = fs::remove_dir_all(&closed_root);
    Ok(())
}

// 覆盖：注入包 id 不合规与入口缺失直接报错；无 body 时不生成模板。
#[test]
fn rejects_invalid_id_and_missing_entry() -> anyhow::Result<()> {
    let root = create_temp_root("inject-invalid")?;
    write_package(&root, &[("index.html", "<html><body>x</body></html>")])?;
    assert!(load_inject_package("Bad_Id", &root, ScriptMode::Host).is_err());
    let _ = fs::remove_dir_all(&root);

    let empty_root = create_temp_root("inject-empty")?;
    assert!(load_inject_package("theme", &empty_root, ScriptMode::Host).is_err());
    let _ = fs::remove_dir_all(&empty_root);

    let fragment_root = create_temp_root("inject-fragment")?;
    write_package(
        &fragment_root,
        &[("index.html", "<div>fragment</div><script>1+1;</script>")],
    )?;
    let package = load_inject_package("theme", &fragment_root, ScriptMode::Host)?;
    let _ = fs::remove_dir_all(&fragment_root);
    assert!(roles(&package, InjectRole::Template).is_empty());
    assert_eq!(roles(&package, InjectRole::Script).len(), 1);
    Ok(())
}
