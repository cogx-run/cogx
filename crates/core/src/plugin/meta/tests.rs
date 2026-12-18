// 本模块单元测试：通过 super 访问父模块私有实现。

use super::parse_index_meta;
use crate::contract::PluginMode;
use crate::contract::PluginName;

fn plugin_name() -> anyhow::Result<PluginName> {
    PluginName::parse("my-tool")
}

#[test]
fn falls_back_to_plugin_name_and_defaults() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let meta = parse_index_meta(&name, b"<html><head><title>  </title></head></html>");
    assert_eq!(meta.title, "my-tool");
    assert_eq!(meta.description, "");
    assert_eq!(meta.version, "0.0.0");
    assert!(meta.keywords.is_empty());
    assert_eq!(meta.default_mode, PluginMode::Dock);
    assert!(meta.navbar);
    assert_eq!(meta.solo.width, 360);
    assert_eq!(meta.solo.height, 480);
    assert!(meta.weblet.is_none());
    assert!(meta.permissions.network.is_empty());
    assert_eq!(meta.config, serde_json::json!({}));
    Ok(())
}

#[test]
fn html_fallbacks_fill_title_description_version_keywords_icon() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let html = r#"<html><head>
            <title>极简番茄钟</title>
            <meta name="description" content="专注工具">
            <meta name="version" content="1.2.3">
            <meta name="keywords" content="番茄, 专注, ">
            <link rel="shortcut icon" href="./assets/icon.png">
        </head></html>"#;
    let meta = parse_index_meta(&name, html.as_bytes());
    assert_eq!(meta.title, "极简番茄钟");
    assert_eq!(meta.description, "专注工具");
    assert_eq!(meta.version, "1.2.3");
    assert_eq!(meta.keywords, vec!["番茄", "专注"]);
    assert_eq!(meta.icon.as_deref(), Some("./assets/icon.png"));
    Ok(())
}

#[test]
fn cogx_meta_overrides_html_and_drops_invalid_items() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let html = r#"<html><head>
            <title>HTML 标题</title>
            <script id="cogx-meta" type="application/json">
            {
              "title": "Meta 标题",
              "description": "描述",
              "defaultMode": "solo",
              "navbar": false,
              "solo": { "width": 300, "height": 240, "minWidth": 420, "frame": true },
              "weblet": { "url": "https://example.com", "userAgent": "UA", "stayInWindow": ["example.com", 3] },
              "permissions": {
                "network": [
                  { "host": "API.Example.com", "reason": "同步" },
                  { "host": "*.bad.com" },
                  { "host": "bad.com/path" }
                ],
                "workspace": [
                  { "access": "read", "reason": "读取" },
                  { "access": "delete" }
                ]
              },
              "config": { "minutes": { "type": "number", "default": 25 } }
            }
            </script>
        </head></html>"#;
    let meta = parse_index_meta(&name, html.as_bytes());
    assert_eq!(meta.title, "Meta 标题");
    assert_eq!(meta.default_mode, PluginMode::Solo);
    assert!(!meta.navbar);
    assert_eq!(meta.solo.width, 420);
    assert_eq!(meta.solo.height, 240);
    assert!(meta.solo.frame);
    let weblet = meta.weblet.as_ref().expect("weblet meta");
    assert_eq!(weblet.url, "https://example.com");
    assert_eq!(weblet.stay_in_window, vec!["example.com"]);
    assert_eq!(meta.permissions.network.len(), 1);
    assert_eq!(meta.permissions.network[0].host, "api.example.com");
    assert_eq!(meta.permissions.workspace.len(), 1);
    assert_eq!(meta.permissions.workspace[0].access, "read");
    assert_eq!(meta.config["minutes"]["default"], 25);
    Ok(())
}

#[test]
fn invalid_icon_and_broken_json_fall_back() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let html = r#"<html><head>
            <title>标题</title>
            <link rel="icon" href="https://evil.example/icon.png">
            <script id="cogx-meta" type="application/json">{ broken</script>
        </head></html>"#;
    let meta = parse_index_meta(&name, html.as_bytes());
    assert_eq!(meta.title, "标题");
    assert_eq!(meta.icon, None);
    Ok(())
}

#[test]
fn fake_meta_tag_inside_script_text_is_ignored() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let html = r#"<html><head><title>Real</title>
            <script>var fake = '<script id="cogx-meta">{"title":"Fake"}</script>';</script>
        </head></html>"#;
    let meta = parse_index_meta(&name, html.as_bytes());
    assert_eq!(meta.title, "Real");
    Ok(())
}

#[test]
fn rejects_weblet_with_invalid_url() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let invalid_urls = [
        "",
        "ftp://example.com",
        "javascript:alert(1)",
        "https://exa mple.com",
        "example.com",
    ];
    for url in invalid_urls {
        let html = format!(
            r#"<html><head><script id="cogx-meta" type="application/json">{{"weblet":{{"url":"{url}"}}}}</script></head></html>"#
        );
        let meta = parse_index_meta(&name, html.as_bytes());
        assert!(meta.weblet.is_none(), "url={url}");
    }
    Ok(())
}

#[test]
fn sanitizes_icon_paths_and_keeps_only_relative_inside_paths() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let invalid_hrefs = [
        "https://example.com/icon.png",
        "/assets/icon.png",
        r"\\server\share\icon.png",
        "../icon.png",
        "assets/../icon.png",
        ".hidden/icon.png",
    ];
    for href in invalid_hrefs {
        let html = format!(r#"<html><head><link rel="icon" href="{href}"></head></html>"#);
        let meta = parse_index_meta(&name, html.as_bytes());
        assert_eq!(meta.icon, None, "href={href}");
    }
    let html = r#"<html><head><link rel="shortcut icon" href=" ./assets/icon.png "></head></html>"#;
    let meta = parse_index_meta(&name, html.as_bytes());
    assert_eq!(meta.icon.as_deref(), Some("./assets/icon.png"));
    Ok(())
}

#[test]
fn clamps_solo_dimensions_and_falls_back_on_invalid_values() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let html = r#"<html><head><script id="cogx-meta" type="application/json">
            { "solo": { "width": 0, "height": 300, "minWidth": 150, "minHeight": 500 } }
        </script></head></html>"#;
    let meta = parse_index_meta(&name, html.as_bytes());
    // width=0 回退默认 360；height 小于 minHeight 被抬到 500
    assert_eq!(meta.solo.width, 360);
    assert_eq!(meta.solo.height, 500);
    assert_eq!(meta.solo.min_width, 150);
    assert_eq!(meta.solo.min_height, 500);

    let html = r#"<html><head><script id="cogx-meta" type="application/json">
            { "solo": { "width": "wide", "height": 18446744073709551615, "minWidth": 400 } }
        </script></head></html>"#;
    let meta = parse_index_meta(&name, html.as_bytes());
    // 类型不符或超出 u32 都回退默认值，再按 minWidth 抬升
    assert_eq!(meta.solo.width, 400);
    assert_eq!(meta.solo.height, 480);
    Ok(())
}

#[test]
fn invalid_utf8_html_does_not_panic_and_falls_back() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let mut html: Vec<u8> = b"<html><head><title>bad ".to_vec();
    html.extend_from_slice(&[0xff, 0xfe]);
    html.extend_from_slice(b"</title></head></html>");
    let meta = parse_index_meta(&name, &html);
    assert_eq!(meta.version, "0.0.0");
    assert_eq!(meta.default_mode, PluginMode::Dock);
    assert_eq!(meta.weblet, None);
    Ok(())
}
