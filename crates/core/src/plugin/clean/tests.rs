// 导入命名清洗与重名追号单元测试：覆盖拼音、非法字符、截断、兜底哈希与追号边界。

use std::collections::BTreeSet;

use super::MAX_CLEAN_PLUGIN_NAME_LEN;
use super::clean_plugin_name;
use super::fallback_plugin_name;
use super::resolve_unique_plugin_name;
use crate::contract::PluginName;

// 覆盖：中文转无声调拼音并以连字符连接，ASCII 与中文混排分别成段。
#[test]
fn cleans_chinese_and_mixed_names_to_pinyin_hyphen_form() {
    assert_eq!(clean_plugin_name("我的工具"), "wo-de-gong-ju");
    assert_eq!(clean_plugin_name("中文插件"), "zhong-wen-cha-jian");
    assert_eq!(clean_plugin_name("我的Tool_2"), "wo-de-tool-2");
    assert_eq!(clean_plugin_name("v2_笔记"), "v2-bi-ji");
}

// 覆盖：大写转小写，非法字符换连字符，连续与首尾连字符被折叠去除。
#[test]
fn folds_illegal_characters_and_hyphens() {
    assert_eq!(clean_plugin_name("MyTool"), "mytool");
    assert_eq!(clean_plugin_name("Hello World!!!"), "hello-world");
    assert_eq!(clean_plugin_name("--a__b..c--"), "a-b-c");
    assert_eq!(clean_plugin_name("  spaces  around  "), "spaces-around");
}

// 覆盖：纯符号、纯 emoji 或空字符串兜底为 plugin-<6位哈希>，结果稳定且合规。
#[test]
fn falls_back_to_stable_hash_for_empty_cleaned_result() -> anyhow::Result<()> {
    let first = clean_plugin_name("!!!");
    let second = clean_plugin_name("!!!");
    assert_eq!(first, second);
    assert!(first.starts_with("plugin-"));
    assert_eq!(first.len(), "plugin-".len() + 6);
    assert!(
        first["plugin-".len()..]
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    );
    PluginName::parse(&first)?;

    let emoji = clean_plugin_name("🎉🚀");
    assert!(emoji.starts_with("plugin-"));
    assert_eq!(emoji.len(), "plugin-".len() + 6);
    PluginName::parse(&emoji)?;

    // 不同输入得到不同兜底名字
    assert_eq!(fallback_plugin_name("!!!"), first);
    assert_ne!(fallback_plugin_name("???"), first);

    let empty = clean_plugin_name("");
    assert!(empty.starts_with("plugin-"));
    PluginName::parse(&empty)?;
    Ok(())
}

// 覆盖：超长名字截断到 60 字符，截断点落在连字符上时去掉末尾连字符。
#[test]
fn truncates_long_names_to_limit() -> anyhow::Result<()> {
    let long_ascii = "a".repeat(100);
    let cleaned = clean_plugin_name(&long_ascii);
    assert_eq!(cleaned.chars().count(), MAX_CLEAN_PLUGIN_NAME_LEN);
    PluginName::parse(&cleaned)?;

    // 每个字符都是独立拼音段，截断边界落在连字符上
    let long_chinese = "中".repeat(40);
    let cleaned_chinese = clean_plugin_name(&long_chinese);
    assert!(cleaned_chinese.chars().count() <= MAX_CLEAN_PLUGIN_NAME_LEN);
    assert!(!cleaned_chinese.ends_with('-'));
    PluginName::parse(&cleaned_chinese)?;
    Ok(())
}

// 覆盖：未占用时保留原名；重名依次追 -1、-2；追号后仍满足长度上限。
#[test]
fn resolves_unique_names_with_numeric_suffixes() -> anyhow::Result<()> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    assert_eq!(resolve_unique_plugin_name("my-tool", &taken), "my-tool");
    taken.insert("my-tool".to_string());
    assert_eq!(resolve_unique_plugin_name("my-tool", &taken), "my-tool-1");
    taken.insert("my-tool-1".to_string());
    assert_eq!(resolve_unique_plugin_name("my-tool", &taken), "my-tool-2");

    // 60 字符原名被占用时先截断再加后缀，结果长度仍不超过 60
    let long_base = "b".repeat(MAX_CLEAN_PLUGIN_NAME_LEN);
    let mut long_taken: BTreeSet<String> = BTreeSet::new();
    long_taken.insert(long_base.clone());
    let candidate = resolve_unique_plugin_name(&long_base, &long_taken);
    assert_eq!(candidate.chars().count(), MAX_CLEAN_PLUGIN_NAME_LEN);
    assert!(candidate.ends_with("-1"));
    PluginName::parse(&candidate)?;
    Ok(())
}

// 覆盖：清洗结果为空时追号也使用兜底哈希名，并对兜底名继续追号。
#[test]
fn resolves_unique_names_for_fallback_candidates() -> anyhow::Result<()> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let fallback = clean_plugin_name("***");
    taken.insert(fallback.clone());
    let candidate = resolve_unique_plugin_name("***", &taken);
    assert_eq!(candidate, format!("{fallback}-1"));
    PluginName::parse(&candidate)?;
    Ok(())
}

// 覆盖：规则冻结的黄金样例——拼音、英文保留小写、兜底哈希精确值。
#[test]
fn golden_cleaning_outputs_are_frozen() {
    assert_eq!(clean_plugin_name("导入测试"), "dao-ru-ce-shi");
    assert_eq!(clean_plugin_name("我的Tool_2"), "wo-de-tool-2");
    assert_eq!(fallback_plugin_name("!!!"), "plugin-866be2");
    assert_eq!(fallback_plugin_name("???"), "plugin-c376d4");
    assert_eq!(fallback_plugin_name("🎉🚀"), "plugin-d68ca6");
    assert_eq!(fallback_plugin_name(""), "plugin-222325");
    // 英文与数字不转拼音，非中文非 ASCII 字符按分隔符处理
    assert_eq!(clean_plugin_name("café"), "caf");
    assert_eq!(clean_plugin_name("a🎉b"), "a-b");
}

// 覆盖：59/60/61 字符长度边界，以及截断点落在连字符上时去掉末尾连字符。
#[test]
fn handles_length_boundaries_on_truncation() -> anyhow::Result<()> {
    assert_eq!(clean_plugin_name(&"a".repeat(59)), "a".repeat(59));
    assert_eq!(clean_plugin_name(&"a".repeat(60)), "a".repeat(60));
    assert_eq!(clean_plugin_name(&"a".repeat(61)), "a".repeat(60));

    // 第 60 个字符正好是连字符：截断后去掉，结果 59 字符
    let boundary = format!("{}-b", "a".repeat(59));
    let cleaned = clean_plugin_name(&boundary);
    assert_eq!(cleaned, "a".repeat(59));
    PluginName::parse(&cleaned)?;

    // 60 字符原名追号时先截断到 58 再加 -1，结果恰为 60
    let long_base = format!("{}-b", "a".repeat(58));
    let cleaned_base = clean_plugin_name(&long_base);
    assert_eq!(cleaned_base.chars().count(), 60);
    let mut taken: BTreeSet<String> = BTreeSet::new();
    taken.insert(cleaned_base);
    let candidate = resolve_unique_plugin_name(&long_base, &taken);
    assert_eq!(candidate.chars().count(), 60);
    assert!(candidate.ends_with("-1"));
    assert!(!candidate.contains("--"));
    PluginName::parse(&candidate)?;
    Ok(())
}
