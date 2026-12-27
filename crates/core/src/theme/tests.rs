// 主题模块单元测试：覆盖 meta.json 校验、CSS 规则、资源内联与目录扫描作用域。

use std::path::Path;

use cogx_fs as fs;

use super::css::extract_css_rules;
use super::css::extract_css_var_references;
use super::css::extract_css_variables;
use super::css::inline_css_url_assets;
use super::css::prefix_css_var_references;
use super::css::prefix_css_variable_name;
use super::css::validate_theme_css;
use super::meta::parse_theme_meta;
use super::preview::ThemePreviewCache;
use super::scan::ThemeScope;
use super::scan::find_theme;
use super::scan::scan_mount_themes;
use super::scan::scan_theme_root;
use super::scan::scan_themes;
use crate::contract::SourceId;
use crate::test_support::create_temp_root;

// 在指定目录写入一个主题包；files 为相对路径与文本内容。
fn write_theme(
    root: &Path,
    directory_name: &str,
    meta: &str,
    files: &[(&str, &str)],
) -> anyhow::Result<()> {
    let directory = root.join(directory_name);
    fs::create_dir_all(&directory)?;
    fs::write(directory.join("meta.json"), meta)?;
    for (relative, content) in files {
        let path = directory.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, content)?;
    }
    Ok(())
}

// 覆盖：主题色阶从 common.css 提取，文件内容变化后缓存失效并返回新色值。
#[test]
fn extracts_theme_preview_and_invalidates_cache() -> anyhow::Result<()> {
    let root = create_temp_root("theme-preview")?;
    write_theme(
        &root,
        "built-in.demo",
        r#"{"ui":["*"],"style":{"common":["./common.css"]}}"#,
        &[(
            "common.css",
            ":root{--background:#f8faff;--foreground:#090f1c;--card:#fdfdff;--primary:#3959a6;--primary-foreground:#fafafa;--secondary:#e5ebf8;--accent:#dfe8fa;--muted:#ecf0f9;--sidebar:#f2f6fe;--border:#d9dee9;--chart-1:#6b85bd;--chart-2:#646cb8;--chart-3:#2264ab;--chart-4:#52468b;--chart-5:#0c476a}",
        )],
    )?;
    let themes = scan_theme_root(&root, ThemeScope::BuiltIn);
    let theme = themes
        .first()
        .ok_or_else(|| anyhow::anyhow!("theme preview fixture missing"))?;
    let cache = ThemePreviewCache::default();
    let first = cache.preview_for_theme(&theme.directory, &theme.meta);
    assert_eq!(first.primary, "#3959a6");
    assert_eq!(first.background, "#f8faff");
    assert_eq!(first.chart.len(), 5);
    assert_eq!(first.chart[4], "#0c476a");

    fs::write(
        theme.directory.join("common.css"),
        ":root{--primary:#112233;--background:#ffffff}",
    )?;
    let second = cache.preview_for_theme(&theme.directory, &theme.meta);
    assert_eq!(second.primary, "#112233");
    assert_eq!(second.background, "#ffffff");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：meta 缺省字段落默认值，`ui` 支持 `*`、`style` 分组与 `navbar` 单串、`readme` 显式路径。
#[test]
fn parses_theme_meta_with_defaults_and_valid_shapes() -> anyhow::Result<()> {
    let raw = r#"{
        "title": " 极光 ",
        "ui": ["built-in.origin"],
        "readme": "./readme.md",
        "style": {
            "common": ["./common.css", "extra.css"],
            "navbar": "./navbar.css"
        }
    }"#;
    let meta = parse_theme_meta("aurora", raw.as_bytes())?;
    assert_eq!(meta.title, "极光");
    assert_eq!(meta.version, "0.0.0");
    assert_eq!(meta.author, "");
    assert_eq!(meta.description, "");
    assert!(meta.keywords.is_empty());
    assert_eq!(meta.ui, vec!["built-in.origin".to_string()]);
    assert_eq!(meta.readme.as_deref(), Some("./readme.md"));
    assert_eq!(
        meta.style.common,
        vec!["./common.css".to_string(), "extra.css".to_string()]
    );
    assert_eq!(meta.style.navbar.as_deref(), Some("./navbar.css"));
    assert!(meta.style.control.is_empty());

    let minimal = parse_theme_meta("plain", br#"{"ui":["*"]}"#)?;
    assert_eq!(minimal.title, "plain");
    assert_eq!(minimal.ui, vec!["*".to_string()]);
    Ok(())
}

// 覆盖：`ui` 必填且非空；非法 UI 标识、风格字段类型、路径与扩展名一律拒绝。
#[test]
fn rejects_invalid_theme_meta_shapes_and_paths() {
    assert!(parse_theme_meta("demo", r#"{"title":"缺少 ui"}"#.as_bytes()).is_err());
    assert!(parse_theme_meta("demo", br#"{"ui":[]}"#).is_err());
    assert!(parse_theme_meta("demo", br#"{"ui":["origin"]}"#).is_err());
    assert!(
        parse_theme_meta(
            "demo",
            br#"{"ui":["built-in.origin"],"style":{"common":"a.css"}}"#
        )
        .is_err()
    );
    assert!(parse_theme_meta("demo", br#"{"ui":["*"],"style":{"common":["a.scss"]}}"#).is_err());
    assert!(
        parse_theme_meta(
            "demo",
            br#"{"ui":["*"],"style":{"common":["../escape.css"]}}"#
        )
        .is_err()
    );
    assert!(
        parse_theme_meta(
            "demo",
            br#"{"ui":["*"],"style":{"common":["./sub/.hidden.css"]}}"#
        )
        .is_err()
    );
    assert!(parse_theme_meta("demo", br#"{"ui":["*"],"style":{"common":["/abs.css"]}}"#).is_err());
    assert!(parse_theme_meta("demo", br#"{"ui":["*"],"style":{"navbar":["./nav.css"]}}"#).is_err());
    assert!(parse_theme_meta("demo", br#"{"ui":["*"],"readme":"./readme.txt"}"#).is_err());
    assert!(parse_theme_meta("demo", br#"{"ui":["*"],"readme":"../readme.md"}"#).is_err());
}

// 覆盖：主题 CSS 禁止 @import（注释里的不算），url() 只允许包内相对路径。
#[test]
fn validates_css_imports_and_urls() {
    assert!(validate_theme_css(":root { --a: 1; }").is_ok());
    assert!(validate_theme_css("/* @import url(x.css); */ body { color: red; }").is_ok());
    assert!(validate_theme_css("@import \"./a.css\";").is_err());
    assert!(validate_theme_css("body { background: url(\"./assets/bg.png\"); }").is_ok());
    assert!(validate_theme_css("body { background: url(assets/bg.png); }").is_ok());
    assert!(validate_theme_css("body { background: url(\"https://evil.test/x.png\"); }").is_err());
    assert!(validate_theme_css("body { background: url(\"//cdn.test/x.png\"); }").is_err());
    assert!(validate_theme_css("body { background: url(\"/abs.png\"); }").is_err());
    assert!(validate_theme_css("body { background: url(\"../a.png\"); }").is_err());
    assert!(validate_theme_css("body { background: url(\"./.hidden.png\"); }").is_err());
    assert!(
        validate_theme_css("body { background: url(\"data:image/png;base64,AAAA\"); }").is_err()
    );
    assert!(validate_theme_css("body { background: url(\"a.png?x=1\"); }").is_err());
    assert!(validate_theme_css("body { background: url(\"a.png#frag\"); }").is_err());
    assert!(validate_theme_css("body { background: url(\"broken").is_err());
}

// 覆盖：提取主题自定义属性时跳过注释、保持声明顺序，并忽略非变量属性。
#[test]
fn extracts_css_variables_in_declaration_order() {
    let css = "/* --ignored: 1; */ :root { --background: #fff; --primary: color-mix(in srgb, #000 20%, #fff); color: red; --radius: 8px; }";
    let variables = extract_css_variables(css);
    assert_eq!(
        variables,
        vec![
            ("--background".to_string(), "#fff".to_string()),
            (
                "--primary".to_string(),
                "color-mix(in srgb, #000 20%, #fff)".to_string()
            ),
            ("--radius".to_string(), "8px".to_string()),
        ]
    );
}

// 覆盖：按选择器从 @layer 基础样式里提取规则，只保留滚动条与选区子集。
#[test]
fn extracts_selected_css_rules_from_layer() {
    let css = "@layer base{:root{--primary:#111} html{user-select:none} ::selection{background:var(--primary)} ::-webkit-scrollbar{width:10px} ::-webkit-scrollbar-thumb{border-width:3px}}\n";
    let rules = extract_css_rules(css, |selector| {
        selector.contains("::-webkit-scrollbar") || selector == "::selection"
    });
    assert_eq!(
        rules,
        "::selection{background:var(--primary)}::-webkit-scrollbar{width:10px}::-webkit-scrollbar-thumb{border-width:3px}"
    );
}

// 覆盖：按出现顺序收集 var() 引用的变量名并去重，非自定义属性引用忽略。
#[test]
fn extracts_css_var_references() {
    let css = "a{color:var(--foreground);background:var(--primary, var(--fallback));border:var(--cogx-window-border);width:var(--foreground)}";
    assert_eq!(
        extract_css_var_references(css),
        vec![
            "--foreground".to_string(),
            "--primary".to_string(),
            "--cogx-window-border".to_string()
        ]
    );
}

// 覆盖：变量名前缀改写只给未带 cogx 前缀的变量加前缀，var() 引用与 fallback 原样保留。
#[test]
fn prefixes_css_variable_references() {
    assert_eq!(
        prefix_css_variable_name("--foreground", "--cogx-"),
        "--cogx-foreground"
    );
    assert_eq!(
        prefix_css_variable_name("--cogx-titlebar-height", "--cogx-"),
        "--cogx-titlebar-height"
    );
    assert_eq!(
        prefix_css_var_references(
            "color-mix(in srgb, var(--foreground) 28%, transparent) var(--cogx-window-border) var(--missing, var(--primary))",
            "--cogx-"
        ),
        "color-mix(in srgb, var(--cogx-foreground) 28%, transparent) var(--cogx-window-border) var(--cogx-missing, var(--primary))"
    );
}

// 覆盖：导航栏相对 url() 内联为 data URL，缺失或越界资源保持原样。
#[test]
fn inlines_theme_assets_for_shadow_dom() -> anyhow::Result<()> {
    let root = create_temp_root("theme-inline")?;
    let theme = root.join("theme");
    fs::create_dir_all(theme.join("assets"))?;
    fs::write(theme.join("assets").join("bg.png"), [1u8, 2, 3, 4])?;
    let css =
        "a { background: url(\"./assets/bg.png\"); } b { background: url(\"./missing.png\"); }";
    let inlined = inline_css_url_assets(&theme, css);
    assert!(inlined.contains("data:image/png;base64,"));
    assert!(inlined.contains("url(\"./missing.png\")"));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：按作用域扫描目录名——内置必须带 built-in 前缀，全局需带来源前缀，工作区私有只写名字并隐式补 local。
#[test]
fn scans_themes_by_scope_and_ignores_invalid_directories() -> anyhow::Result<()> {
    let root = create_temp_root("theme-scan")?;
    let built_in = root.join("built-in");
    let global = root.join("global");
    let workspace = root.join("workspace");
    fs::create_dir_all(&built_in)?;
    fs::create_dir_all(&global)?;
    fs::create_dir_all(&workspace)?;

    write_theme(
        &built_in,
        "built-in.demo",
        r#"{"ui":["*"],"title":"内置示例"}"#,
        &[("common.css", ":root{}")],
    )?;
    write_theme(
        &built_in,
        "other.demo",
        r#"{"ui":["*"]}"#,
        &[("common.css", ":root{}")],
    )?;
    write_theme(
        &global,
        "official.aurora",
        r#"{"ui":["*"],"readme":"./readme.md"}"#,
        &[("common.css", ":root{}"), ("readme.md", "# 极光")],
    )?;
    write_theme(
        &workspace,
        "my-theme",
        r#"{"ui":["built-in.origin"],"style":{"common":["common.css"],"navbar":"navbar.css"}}"#,
        &[("common.css", "a{}"), ("navbar.css", "b{}")],
    )?;

    // 非合规目录与声明文件缺失或非法的主题一律忽略。
    let bad_meta = workspace.join("bad-meta");
    fs::create_dir_all(&bad_meta)?;
    fs::write(bad_meta.join("meta.json"), "{\"title\":\"no ui\"}")?;
    write_theme(
        &workspace,
        "bad-name.theme",
        r#"{"ui":["*"]}"#,
        &[("common.css", ":root{}")],
    )?;
    write_theme(
        &workspace,
        "missing-file",
        r#"{"ui":["*"],"style":{"common":["missing.css"]}}"#,
        &[],
    )?;
    write_theme(
        &workspace,
        "bad-css",
        r#"{"ui":["*"],"style":{"common":["common.css"]}}"#,
        &[("common.css", "@import \"./x.css\";")],
    )?;
    write_theme(
        &workspace,
        "local.explicit",
        r#"{"ui":["*"]}"#,
        &[("common.css", ":root{}")],
    )?;

    let workspace_themes = scan_theme_root(&workspace, ThemeScope::Workspace);
    assert_eq!(workspace_themes.len(), 1);
    assert_eq!(workspace_themes[0].theme_id, "local.my-theme");
    assert_eq!(
        workspace_themes[0].meta.style.navbar.as_deref(),
        Some("navbar.css")
    );

    let all = scan_themes(&built_in, &global, Some(&workspace), &[]);
    let mut ids: Vec<String> = all.iter().map(|theme| theme.theme_id.clone()).collect();
    ids.sort();
    assert_eq!(
        ids,
        vec![
            "built-in.demo".to_string(),
            "local.my-theme".to_string(),
            "official.aurora".to_string()
        ]
    );

    // 工作区私有主题只在传入工作区根时可见；内置与全局不传工作区也能找到。
    assert!(find_theme(&built_in, &global, None, &[], "local.my-theme").is_none());
    assert!(find_theme(&built_in, &global, Some(&workspace), &[], "local.my-theme").is_some());
    assert!(find_theme(&built_in, &global, None, &[], "built-in.demo").is_some());
    assert!(find_theme(&built_in, &global, None, &[], "official.aurora").is_some());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：随包内置的 origin 主题共 16 套，全部通过 meta 与 CSS 校验。
#[test]
fn bundled_origin_themes_are_valid_and_complete() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("themes");
    let themes = scan_theme_root(&root, ThemeScope::BuiltIn);
    assert_eq!(themes.len(), 16);
    let mut ids: Vec<String> = themes.iter().map(|theme| theme.theme_id.clone()).collect();
    ids.sort();
    for expected in [
        "built-in.origin-light",
        "built-in.origin-dark",
        "built-in.origin-red-light",
        "built-in.origin-red-dark",
        "built-in.origin-orange-light",
        "built-in.origin-orange-dark",
        "built-in.origin-yellow-light",
        "built-in.origin-yellow-dark",
        "built-in.origin-green-light",
        "built-in.origin-green-dark",
        "built-in.origin-cyan-light",
        "built-in.origin-cyan-dark",
        "built-in.origin-blue-light",
        "built-in.origin-blue-dark",
        "built-in.origin-purple-light",
        "built-in.origin-purple-dark",
    ] {
        assert!(ids.iter().any(|id| id == expected), "missing {expected}");
    }
    assert!(!ids.iter().any(|id| id.contains("sujianbai")));
}

// 覆盖：挂载源目录按 0–1 级扫描主题，目录名即主题名，来源取挂载源标识，可按标识查找。
#[test]
fn scans_mount_source_themes_with_mount_source_id() -> anyhow::Result<()> {
    let root = create_temp_root("theme-mount")?;
    let mount = root.join("mount");
    write_theme(
        &mount,
        "mounted-demo",
        r#"{"title":"挂载主题","ui":["*"],"style":{"common":["./common.css"]}}"#,
        &[("common.css", ":root{--background:#fff;}")],
    )?;
    let source = SourceId::parse("mount-00000000000000000000000000000001")?;
    let themes = scan_mount_themes(&mount, source.clone());
    assert_eq!(themes.len(), 1);
    assert_eq!(
        themes[0].theme_id,
        format!("{}.mounted-demo", source.as_str())
    );
    assert_eq!(themes[0].scope, ThemeScope::Mount);
    let found = find_theme(
        &root.join("built-in"),
        &root.join("global"),
        None,
        &[(source, mount.clone())],
        &themes[0].theme_id,
    );
    assert!(found.is_some());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
