// Weblet 页面内容解析单元测试：通过 super 访问父模块私有实现。

use cogx_fs as fs;
use std::path::Path;

use super::ASSET_PLACEHOLDER_PREFIX;
use super::load_weblet_page_content;
use crate::test_support::create_temp_root;

// 写入一组文件到插件目录，值以 `/` 结尾的键表示创建目录。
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

// 覆盖：完整解析正文、样式、脚本与资源，占位地址按包根解析且资源按路径排序。
#[test]
fn loads_weblet_page_content_with_assets_and_scripts() -> anyhow::Result<()> {
    let root = create_temp_root("weblet-content")?;
    write_package(
        &root,
        &[
            (
                "index.html",
                r#"<!DOCTYPE html><html><head>
                    <title>Demo</title>
                    <link rel="stylesheet" href="./styles/app.css">
                    <style>.inline { background: url("./img/bg.png"); }</style>
                </head><body>
                    <div class="box"><img src="./img/logo.png" alt="logo"></div>
                    <script src="./site.js"></script>
                    <script>window.__inline = true;</script>
                </body></html>"#,
            ),
            (
                "styles/app.css",
                ".root { background: url('../img/bg.png'); }",
            ),
            ("site.js", "window.__site = 1;"),
            ("img/bg.png", "BG"),
            ("img/logo.png", "LOGO"),
        ],
    )?;
    let content = load_weblet_page_content(&root)?;
    let _ = fs::remove_dir_all(&root);

    assert!(
        content
            .template_html
            .contains(&format!("{ASSET_PLACEHOLDER_PREFIX}img/logo.png"))
    );
    assert!(!content.template_html.contains("<link"));
    assert!(!content.template_html.contains("<script"));
    assert_eq!(content.styles.len(), 2);
    assert!(content.styles[0].contains(&format!("{ASSET_PLACEHOLDER_PREFIX}img/bg.png")));
    assert!(content.styles[1].contains(&format!("{ASSET_PLACEHOLDER_PREFIX}img/bg.png")));
    assert_eq!(
        content.scripts,
        vec!["window.__site = 1;", "window.__inline = true;"]
    );
    let paths: Vec<&str> = content
        .assets
        .iter()
        .map(|asset| asset.path.as_str())
        .collect();
    assert_eq!(paths, vec!["img/bg.png", "img/logo.png"]);
    assert_eq!(content.assets[0].media_type, "image/png");
    assert_eq!(content.assets[0].bytes, b"BG");
    Ok(())
}

// 覆盖：cogx-meta 配置脚本不进入正文模板，非脚本类型的内联脚本保留在模板中。
#[test]
fn skips_meta_script_and_keeps_non_javascript_scripts() -> anyhow::Result<()> {
    let root = create_temp_root("weblet-meta")?;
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
    let content = load_weblet_page_content(&root)?;
    let _ = fs::remove_dir_all(&root);

    assert!(!content.template_html.contains("cogx-meta"));
    assert!(
        content
            .template_html
            .contains(r#"<script type="application/json" id="data">{"n":1}</script>"#)
    );
    assert_eq!(content.scripts, vec!["window.__page = 1;"]);
    Ok(())
}

// 覆盖：越界路径、缺失脚本与缺少入口文件都直接报错。
#[test]
fn rejects_escape_missing_file_and_missing_entry() -> anyhow::Result<()> {
    let escape_root = create_temp_root("weblet-escape")?;
    write_package(
        &escape_root,
        &[(
            "index.html",
            r#"<html><body><img src="../outside.png"></body></html>"#,
        )],
    )?;
    assert!(load_weblet_page_content(&escape_root).is_err());
    let _ = fs::remove_dir_all(&escape_root);

    let missing_root = create_temp_root("weblet-missing")?;
    write_package(
        &missing_root,
        &[(
            "index.html",
            r#"<html><body><script src="./missing.js"></script></body></html>"#,
        )],
    )?;
    assert!(load_weblet_page_content(&missing_root).is_err());
    let _ = fs::remove_dir_all(&missing_root);

    let empty_root = create_temp_root("weblet-empty")?;
    assert!(load_weblet_page_content(&empty_root).is_err());
    let _ = fs::remove_dir_all(&empty_root);
    Ok(())
}
