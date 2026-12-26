// 本模块单元测试：通过 super 访问父模块私有实现。

use super::parse_index_meta;
use super::parse_index_readme;
use super::rewrite_index_title;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::PluginReadme;

// 固定使用同一个合法插件名，保证标题兜底断言稳定。
fn plugin_name() -> anyhow::Result<PluginName> {
    PluginName::parse("my-tool")
}

// 覆盖：HTML 缺失或为空时，标题兜底为插件名，其余字段落到默认值。
#[test]
fn falls_back_to_plugin_name_and_defaults() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let meta = parse_index_meta(&name, b"<html><head><title>  </title></head></html>");
    assert_eq!(meta.title, "my-tool");
    assert_eq!(meta.description, "");
    assert_eq!(meta.version, "0.0.0");
    assert!(meta.keywords.is_empty());
    assert_eq!(meta.default_mode, PluginMode::Dock);
    assert!(!meta.navbar);
    assert_eq!(meta.solo.width, 360);
    assert_eq!(meta.solo.height, 480);
    assert!(meta.weblet.is_none());
    assert!(meta.permissions.network.is_empty());
    assert_eq!(meta.config, serde_json::json!({}));
    Ok(())
}

// 覆盖：没有 cogx-meta 时从 title/meta/link 标签补齐基础字段。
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

// 覆盖：cogx-meta 优先于 HTML 字段，非法权限条目被丢弃，solo 按最小尺寸抬升。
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
              "solo": { "width": 300, "height": 240, "minWidth": 420, "titlebar": false, "resizable": false, "transparent": true },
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
    assert!(!meta.solo.titlebar);
    assert!(!meta.solo.resizable);
    assert!(meta.solo.transparent);
    let weblet = meta
        .weblet
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("weblet meta missing"))?;
    assert_eq!(weblet.url, "https://example.com");
    assert_eq!(weblet.stay_in_window, vec!["example.com"]);
    assert_eq!(meta.permissions.network.len(), 1);
    assert_eq!(meta.permissions.network[0].host, "api.example.com");
    assert_eq!(meta.permissions.workspace.len(), 1);
    assert_eq!(meta.permissions.workspace[0].access, "read");
    assert!(meta.permissions.csp.static_assets.is_none());
    assert_eq!(meta.config["minutes"]["default"], 25);
    Ok(())
}

// 覆盖：网络权限保留端口；CSP 放宽项只认 static 对象并读取 reason。
#[test]
fn parses_network_port_and_csp_static_permission() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let html = r#"<html><head>
            <script id="cogx-meta" type="application/json">
            {
              permissions: {
                network: [
                  { host: "127.0.0.1:8080", reason: "本地服务" },
                  { host: "api.example.com:443" },
                ],
                csp: {
                  static: { reason: "显示远程封面与字体" },
                },
              },
            }
            </script>
        </head></html>"#;
    let meta = parse_index_meta(&name, html.as_bytes());
    assert_eq!(meta.permissions.network.len(), 2);
    assert_eq!(meta.permissions.network[0].host, "127.0.0.1:8080");
    assert_eq!(meta.permissions.network[1].host, "api.example.com:443");
    let csp = meta
        .permissions
        .csp
        .static_assets
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("csp static permission missing"))?;
    assert_eq!(csp.reason.as_deref(), Some("显示远程封面与字体"));

    let invalid = r#"<html><head><script id="cogx-meta" type="application/json">
        { permissions: { csp: { static: true, other: { reason: "忽略" } } } }
    </script></head></html>"#;
    let dropped = parse_index_meta(&name, invalid.as_bytes());
    assert!(dropped.permissions.csp.static_assets.is_none());
    Ok(())
}

// 覆盖：外部图标地址被拒，损坏的 cogx-meta JSON 不影响 HTML 兜底字段。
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

// 覆盖：脚本正文里的伪 cogx-meta 标签不会被当成配置解析。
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

// 覆盖：非 http/https、含空白或空字符串的 weblet URL 使 weblet 失效。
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

// 覆盖：图标只保留插件目录内相对路径，越界/绝对/外部地址一律丢弃。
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

// 覆盖：solo 宽高为 0、类型错误或超出 u32 时回退默认，并受最小尺寸约束。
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

// 覆盖：非法 UTF-8 字节不会触发 panic，解析结果落到默认值。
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

// 覆盖：Markdown 形式的 #cogx-readme 从 script 标签提取并去除首尾空白。
#[test]
fn parses_markdown_readme_script() {
    let html = r#"<html><head>
        <script id="cogx-readme" type="text/markdown">
          # 标题

          - 条目
        </script>
    </head></html>"#;
    assert_eq!(
        parse_index_readme(html.as_bytes()),
        Some(PluginReadme::Markdown {
            content: "# 标题\n\n          - 条目".to_string()
        })
    );
}

// 覆盖：HTML 形式的 #cogx-readme 从 template 标签提取并保留内部标签。
#[test]
fn parses_html_readme_template() {
    let html = r#"<html><head>
        <template id="cogx-readme">
          <style>.tip { color: red; }</style>
          <div class="tip">欢迎</div>
        </template>
    </head></html>"#;
    assert_eq!(
        parse_index_readme(html.as_bytes()),
        Some(PluginReadme::Html {
            content: "<style>.tip { color: red; }</style>\n          <div class=\"tip\">欢迎</div>"
                .to_string()
        })
    );
}

// 覆盖：缺失或空白说明书返回 None，非说明书标签不影响解析。
#[test]
fn missing_or_empty_readme_returns_none() {
    let html = r#"<html><head>
        <script id="other">
          # not readme
        </script>
        <script id="cogx-readme" type="text/markdown">   </script>
    </head></html>"#;
    assert_eq!(parse_index_readme(html.as_bytes()), None);
    assert_eq!(parse_index_readme(b"<html></html>"), None);
}

// 覆盖：宽松 JSON（注释、尾逗号、无引号键名）能正常解析，字符串内的注释符号不被误删。
#[test]
fn accepts_lenient_jsonc_meta() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let html = r#"<html><head>
        <script id="cogx-meta" type="application/json">
        {
          // 行注释
          title: "极简番茄钟",
          description: "带 // 与 /* 符号的说明",
          defaultMode: "solo",
          solo: {
            width: 320,
            height: 240,
            titlebar: false,
          },
          /* 块注释 */
          permissions: {
            network: [
              { host: "api.example.com", reason: "同步" },
            ],
          },
        }
        </script>
    </head></html>"#;
    let meta = parse_index_meta(&name, html.as_bytes());
    assert_eq!(meta.title, "极简番茄钟");
    assert_eq!(meta.description, "带 // 与 /* 符号的说明");
    assert_eq!(meta.default_mode, PluginMode::Solo);
    assert_eq!(meta.solo.width, 320);
    assert_eq!(meta.solo.height, 240);
    assert!(!meta.solo.titlebar);
    assert_eq!(meta.permissions.network.len(), 1);
    assert_eq!(meta.permissions.network[0].host, "api.example.com");
    Ok(())
}

// 覆盖：脚本内容开头的 UTF-8 BOM 会被忽略，宽松 JSONC 仍能解析。
#[test]
fn accepts_bom_before_jsonc_meta() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let html = "<html><head><script id=\"cogx-meta\" type=\"application/json\">\u{feff}{ // 注释\n title: \"带 BOM\" }</script></head></html>";
    let meta = parse_index_meta(&name, html.as_bytes());
    assert_eq!(meta.title, "带 BOM");
    Ok(())
}

// 覆盖：改写标题同时更新 #cogx-meta.title 与 <title>，并保留其它元数据字段。
#[test]
fn rewrite_index_title_updates_meta_and_title() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let html = r#"<html><head><script id="cogx-meta">{ title: "旧标题", navbar: true }</script><title>旧标题</title></head><body></body></html>"#;
    let rewritten = rewrite_index_title(html.as_bytes(), "新标题")?;
    let meta = parse_index_meta(&name, &rewritten);
    assert_eq!(meta.title, "新标题");
    assert!(meta.navbar);
    let text = String::from_utf8(rewritten)?;
    assert!(text.contains("<title>新标题</title>"));
    Ok(())
}

// 覆盖：没有 <title> 时插入 <head>，没有 <head> 时前置；尖括号会被转义。
#[test]
fn rewrite_index_title_inserts_missing_title() -> anyhow::Result<()> {
    let name = plugin_name()?;
    let with_head = rewrite_index_title(b"<html><head></head><body>ok</body></html>", "A & B")?;
    let text = String::from_utf8(with_head)?;
    assert!(text.contains("<head><title>A & B</title></head>"));
    assert_eq!(parse_index_meta(&name, text.as_bytes()).title, "A & B");
    let without_head = rewrite_index_title(b"<div>plain</div>", "标题")?;
    let text = String::from_utf8(without_head)?;
    assert!(text.starts_with("<title>标题</title>"));
    let escaped = rewrite_index_title(b"<div>plain</div>", "A </title> B")?;
    let escaped_text = String::from_utf8(escaped)?;
    assert!(escaped_text.starts_with("<title>A &lt;/title&gt; B</title>"));
    Ok(())
}

// 覆盖：空标题与非 UTF-8 HTML 在改写时被拒绝。
#[test]
fn rewrite_index_title_rejects_empty_and_invalid_utf8() {
    assert!(rewrite_index_title(b"<html></html>", "  ").is_err());
    assert!(rewrite_index_title(&[0xff, 0xfe], "标题").is_err());
}
