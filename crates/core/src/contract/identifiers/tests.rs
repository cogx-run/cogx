// 本模块单元测试：通过 super 访问父模块私有实现。

use super::DeveloperId;
use super::EventName;
use super::PluginId;
use super::PluginMode;
use super::PluginName;
use super::PluginNamespace;
use super::RESERVED_KEYWORDS;
use super::SourceId;
use super::WorkspaceId;
use super::is_reserved_keyword;
use super::is_valid_label;

// 覆盖：共享标签校验的长度、字符集与首尾字母数字约束。
#[test]
fn shared_label_validation_enforces_rfc1123_subset() {
    assert!(is_valid_label("local"));
    assert!(is_valid_label("a1-b2"));
    assert!(is_valid_label(&"a".repeat(PluginName::MAX_LEN)));
    assert!(!is_valid_label(""));
    assert!(!is_valid_label(&"a".repeat(PluginName::MAX_LEN + 1)));
    let invalid = ["-a", "a-", "A", "a_b", "a.b", "工具"];
    for value in invalid {
        assert!(!is_valid_label(value), "should reject {value}");
    }
}

// 覆盖：`_cogx_` 前缀事件可解析但禁止 emit 与订阅，普通事件与保留事件订阅规则保持原样。
#[test]
fn internal_event_prefix_cannot_be_emitted_or_subscribed() -> anyhow::Result<()> {
    assert!(super::EventName::parse(crate::contract::PLUGIN_INTERNAL_INJECT_EVENT)?.is_internal());
    assert!(
        super::EventName::parse_for_emit(crate::contract::PLUGIN_INTERNAL_INJECT_EVENT).is_err()
    );
    assert!(
        super::EventName::parse_for_subscribe(crate::contract::PLUGIN_INTERNAL_INJECT_EVENT)
            .is_err()
    );
    assert!(super::EventName::parse_for_emit("ping").is_ok());
    assert!(super::EventName::parse_for_subscribe("ping").is_ok());
    assert!(super::EventName::parse_for_subscribe("show").is_ok());
    Ok(())
}

// 覆盖：合法工作区短 ID 解析后保持原字符串。
#[test]
fn workspace_id_accepts_valid_values() -> anyhow::Result<()> {
    let values = ["w-00", "w-09", "w-0a", "w-zz"];
    for value in values {
        let id = WorkspaceId::parse(value)?;
        assert_eq!(id.as_str(), value);
        assert_eq!(id.to_string(), value);
    }
    Ok(())
}

// 覆盖：长度、前缀、大小写与非 base36 后缀全部拒绝。
#[test]
fn workspace_id_rejects_invalid_values() {
    let values = ["", "w-0", "w-000", "w-0_", "W-00", "w-0A", "x-00", "ww00"];
    for value in values {
        assert!(WorkspaceId::parse(value).is_err(), "should reject {value}");
    }
}

// 覆盖：工作区短 ID JSON 往返一致，非法值反序列化失败。
#[test]
fn workspace_id_round_trips_through_json() -> anyhow::Result<()> {
    let id = WorkspaceId::parse("w-0a")?;
    let json = serde_json::to_string(&id)?;
    assert_eq!(json, "\"w-0a\"");
    let parsed: WorkspaceId = serde_json::from_str(&json)?;
    assert_eq!(parsed, id);
    assert!(serde_json::from_str::<WorkspaceId>("\"w-0A\"").is_err());
    Ok(())
}

// 覆盖：短 ID 从 w-00 起按 base36 顺序取最小可用值。
#[test]
fn workspace_id_allocates_smallest_available() -> anyhow::Result<()> {
    let empty: [WorkspaceId; 0] = [];
    assert_eq!(WorkspaceId::allocate(&empty)?, WorkspaceId::parse("w-00")?);

    let used = vec![WorkspaceId::parse("w-00")?];
    assert_eq!(WorkspaceId::allocate(&used)?, WorkspaceId::parse("w-01")?);

    let used = vec![WorkspaceId::parse("w-00")?, WorkspaceId::parse("w-02")?];
    assert_eq!(WorkspaceId::allocate(&used)?, WorkspaceId::parse("w-01")?);

    let used = vec![WorkspaceId::parse("w-09")?];
    assert_eq!(WorkspaceId::allocate(&used)?, WorkspaceId::parse("w-00")?);

    let used = vec![WorkspaceId::parse("w-00")?, WorkspaceId::parse("w-0a")?];
    assert_eq!(WorkspaceId::allocate(&used)?, WorkspaceId::parse("w-01")?);
    Ok(())
}

// 覆盖：1296 个短 ID 全被占用后分配报错。
#[test]
fn workspace_id_reports_exhausted_pool() -> anyhow::Result<()> {
    let mut used = Vec::new();
    for index in 0..WorkspaceId::POOL_SIZE {
        let id = super::WorkspaceId::from_index(index)?;
        used.push(id);
    }
    assert!(WorkspaceId::allocate(&used).is_err());
    Ok(())
}

// 覆盖：来源标识接受全部保留来源与规范哈希来源，非法名称与非法哈希被拒。
#[test]
fn source_id_accepts_reserved_sources_and_rejects_invalid() -> anyhow::Result<()> {
    let built_in = SourceId::parse("built-in")?;
    assert_eq!(built_in.as_str(), "built-in");
    assert_eq!(SourceId::built_in(), built_in);
    assert!(built_in.is_built_in());
    assert!(!built_in.is_mount());
    assert!(!built_in.is_local());

    let source = SourceId::parse("local")?;
    assert_eq!(source.as_str(), "local");
    assert_eq!(SourceId::local(), source);
    assert!(source.is_local());
    assert!(!source.is_built_in());
    assert!(!source.is_mount());

    for reserved in ["official", "steam", "cogx-run"] {
        let parsed = SourceId::parse(reserved)?;
        assert_eq!(parsed.as_str(), reserved);
        assert!(!parsed.is_built_in());
        assert!(!parsed.is_local());
        assert!(!parsed.is_mount());
    }

    let mount_text = "mount-0123456789abcdef0123456789abcdef";
    let mount = SourceId::parse(mount_text)?;
    assert_eq!(mount.as_str(), mount_text);
    assert!(mount.is_mount());
    assert!(!mount.is_built_in());

    let net_text = "net-0123456789abcdef0123456789abcdef";
    let net = SourceId::parse(net_text)?;
    assert_eq!(net.as_str(), net_text);
    assert!(!net.is_mount());
    assert!(!net.is_local());

    let invalid = [
        "builtin",
        "BUILT-IN",
        "Official",
        "cogx_run",
        "local.local",
        "unknown",
        "mount-0123456789abcdef0123456789abcde",
        "mount-0123456789ABCDEF0123456789abcdef",
        "mount-0123456789abcdef0123456789abcdeg",
        "mount-",
        "net-0123456789abcdef0123456789abcde",
        "net-0123456789ABCDEF0123456789abcdef",
        "net-0123456789abcdef0123456789abcdeg",
        "net-",
    ];
    for value in invalid {
        assert!(SourceId::parse(value).is_err(), "should reject {value}");
    }
    Ok(())
}

// 覆盖：挂载源标识满足域名标签 ≤63 字节与字符约束，拼出的插件域整体 ≤255 字节。
#[test]
fn mount_source_label_fits_dns_limits() -> anyhow::Result<()> {
    let mount_text = "mount-0123456789abcdef0123456789abcdef";
    assert_eq!(SourceId::MOUNT_LEN, 38);
    const {
        assert!(SourceId::MOUNT_LEN <= 63);
    }
    assert!(is_valid_label(mount_text));
    let source = SourceId::parse(mount_text)?;
    assert!(source.is_mount());

    let workspace = WorkspaceId::parse("w-zz")?;
    let longest_name = PluginName::parse(&"a".repeat(PluginName::MAX_LEN))?;
    let domain = crate::identity::plugin_domain(&longest_name, &source, &workspace);
    assert!(domain.len() <= 255);
    for label in domain.split('.') {
        assert!(label.len() <= 63, "label too long: {label}");
    }
    Ok(())
}

// 覆盖：插件名长度上限与标签字符集校验。
#[test]
fn plugin_name_enforces_rfc1123_subset() -> anyhow::Result<()> {
    let valid = ["a", "a-b", "my-tool-1", "0", "a1b2"];
    for value in valid {
        let name = PluginName::parse(value)?;
        assert_eq!(name.as_str(), value);
    }
    let max_len = "a".repeat(PluginName::MAX_LEN);
    assert!(PluginName::parse(&max_len).is_ok());
    let too_long = "a".repeat(PluginName::MAX_LEN + 1);
    assert!(PluginName::parse(&too_long).is_err());

    let invalid = ["", "-a", "a-", "My-Tool", "my_tool", "my tool", "工具"].as_slice();
    for value in invalid {
        assert!(PluginName::parse(value).is_err(), "should reject {value}");
    }
    Ok(())
}

// 覆盖：插件标识与来源/插件名互转，多段或非法写法被拒。
#[test]
fn plugin_id_parses_and_parts_round_trip() -> anyhow::Result<()> {
    let id = PluginId::parse("local.my-tool")?;
    assert_eq!(id.as_str(), "local.my-tool");
    assert_eq!(id.source()?.as_str(), "local");
    assert_eq!(id.plugin_name()?.as_str(), "my-tool");

    let built_in = PluginId::parse("built-in.clock")?;
    assert_eq!(built_in.source()?.as_str(), "built-in");
    assert_eq!(built_in.plugin_name()?.as_str(), "clock");

    let official = PluginId::parse("official.pomodoro")?;
    assert_eq!(official.source()?.as_str(), "official");
    assert_eq!(official.plugin_name()?.as_str(), "pomodoro");

    let source = SourceId::local();
    let name = PluginName::parse("my-tool")?;
    assert_eq!(PluginId::from_parts(&source, &name), id);

    let invalid = [
        "local",
        "local.",
        ".tool",
        "local.a.b",
        "unknown.pomodoro",
        "local.My-Tool",
    ];
    for value in invalid {
        assert!(PluginId::parse(value).is_err(), "should reject {value}");
    }
    Ok(())
}

// 覆盖：插件标识 JSON 往返一致，非法值反序列化失败。
#[test]
fn plugin_id_round_trips_through_json() -> anyhow::Result<()> {
    let id = PluginId::parse("local.my-tool")?;
    let json = serde_json::to_string(&id)?;
    assert_eq!(json, "\"local.my-tool\"");
    let parsed: PluginId = serde_json::from_str(&json)?;
    assert_eq!(parsed, id);
    assert!(serde_json::from_str::<PluginId>("\"bad\"").is_err());
    Ok(())
}

// 覆盖：开发者云身份格式至少 2 位 slug、标签规则、保留词整词与前缀拦截。
#[test]
fn developer_id_enforces_prefix_label_and_reservation() -> anyhow::Result<()> {
    for valid in [
        "cog-mo7",
        "cog-ab",
        "cog-a1-b2",
        "cog-steampunk",
        "cog-mo7-admin",
    ] {
        let id = DeveloperId::parse(valid)?;
        assert_eq!(id.as_str(), valid);
        assert_eq!(id.to_string(), valid);
    }
    let mo7 = DeveloperId::parse("cog-mo7")?;
    assert_eq!(mo7.slug(), "mo7");

    let invalid = [
        "",
        "mo7",
        "cog-",
        "cog-a",
        "COG-mo7",
        "cog-Mo7",
        "cog--a",
        "cog-a-",
        "cog-a_b",
        "cog-a.b",
        "cog-工具",
        "cog-steam",
        "cog-steam-x",
        "cog-admin",
        "cog-admin-2",
        "cog-cogx",
        "cog-cog",
        "cog-official",
        "cog-built-in",
        "cog-cogx-run",
    ];
    for value in invalid {
        assert!(DeveloperId::parse(value).is_err(), "should reject {value}");
    }
    let too_long = format!("cog-{}", "a".repeat(DeveloperId::SLUG_MAX_LEN + 1));
    assert!(DeveloperId::parse(&too_long).is_err());
    Ok(())
}

// 覆盖：开发者云身份 JSON 往返一致，非法值反序列化失败。
#[test]
fn developer_id_round_trips_through_json() -> anyhow::Result<()> {
    let id = DeveloperId::parse("cog-mo7")?;
    let json = serde_json::to_string(&id)?;
    assert_eq!(json, "\"cog-mo7\"");
    let parsed: DeveloperId = serde_json::from_str(&json)?;
    assert_eq!(parsed, id);
    assert!(serde_json::from_str::<DeveloperId>("\"mo7\"").is_err());
    Ok(())
}

// 覆盖：插件标识支持来源与开发者两种命名空间，命名空间前缀判定与错误边界明确。
#[test]
fn plugin_id_supports_developer_namespace() -> anyhow::Result<()> {
    let id = PluginId::parse("cog-mo7.pomodoro")?;
    assert_eq!(id.as_str(), "cog-mo7.pomodoro");
    assert!(id.is_developer());
    assert_eq!(id.namespace()?.as_str(), "cog-mo7");
    assert!(matches!(id.namespace()?, PluginNamespace::Developer(_)));
    assert_eq!(
        id.developer_id()?.map(|value| value.as_str().to_string()),
        Some("cog-mo7".to_string())
    );
    assert!(id.source().is_err());
    assert_eq!(id.plugin_name()?.as_str(), "pomodoro");

    let developer = DeveloperId::parse("cog-mo7")?;
    let name = PluginName::parse("pomodoro")?;
    assert_eq!(PluginId::from_developer_parts(&developer, &name), id);
    assert_eq!(
        PluginId::from_namespace(&PluginNamespace::Developer(developer), &name),
        id
    );

    // `cogx-run` 是来源而不是开发者云身份，前缀判定只认 `cog-`。
    let source_id = PluginId::parse("cogx-run.pomodoro")?;
    assert!(!source_id.is_developer());
    assert_eq!(source_id.source()?.as_str(), "cogx-run");
    assert!(source_id.developer_id()?.is_none());
    assert!(matches!(source_id.namespace()?, PluginNamespace::Source(_)));

    let invalid = [
        "cog-.pomodoro",
        "cog-mo7.",
        "cog-steam.pomodoro",
        "cog-admin-1.pomodoro",
        "cog-mo7.a.b",
        "cogx.mo7.pomodoro",
    ];
    for value in invalid {
        assert!(PluginId::parse(value).is_err(), "should reject {value}");
    }

    let workspace = WorkspaceId::parse("w-00")?;
    let domain = crate::identity::plugin_domain_of(&id, &workspace)?;
    assert_eq!(domain, "pomodoro.cog-mo7.w-00.localhost");
    assert_eq!(
        crate::identity::plugin_domain_for_namespace(&name, "cog-mo7", &workspace),
        domain
    );
    Ok(())
}

// 覆盖：GitHub 源标识按仓库哈希解析，仓库输入归一化接受常见写法并拒绝非法格式。
#[test]
fn github_repo_normalization_and_source_id() -> anyhow::Result<()> {
    let (repo, source_id) =
        crate::identity::github_source_id_for_repo("https://github.com/Mo7/Plugins.git/")?;
    assert_eq!(repo, "mo7/plugins");
    assert!(source_id.as_str().starts_with("github-"));
    assert_eq!(source_id.as_str().len(), SourceId::GITHUB_LEN);
    assert!(source_id.is_github());
    assert!(!source_id.is_mount());
    assert_eq!(SourceId::parse(source_id.as_str())?, source_id);

    let (same_repo, same_id) = crate::identity::github_source_id_for_repo("Mo7/Plugins")?;
    assert_eq!(same_repo, repo);
    assert_eq!(same_id, source_id);

    let (www_repo, www_id) =
        crate::identity::github_source_id_for_repo("www.github.com/mo7/plugins")?;
    assert_eq!(www_repo, repo);
    assert_eq!(www_id, source_id);

    for invalid in [
        "",
        "mo7",
        "mo7/",
        "/plugins",
        "mo7/plugins/extra",
        "mo7/pl ugins",
    ] {
        assert!(
            crate::identity::github_source_id_for_repo(invalid).is_err(),
            "should reject {invalid}"
        );
    }

    let bad = format!("github-{}", "a".repeat(31));
    assert!(SourceId::parse(&bad).is_err());
    Ok(())
}

// 覆盖：保留词表有序、唯一、符合标签规则，包含关键保留名，匹配规则为整词或前缀段。
#[test]
fn reserved_keywords_are_sorted_unique_and_match_prefix_segments() {
    for pair in RESERVED_KEYWORDS.windows(2) {
        assert!(
            pair[0] < pair[1],
            "reserved keywords out of order: {pair:?}"
        );
    }
    for keyword in RESERVED_KEYWORDS {
        assert!(
            is_valid_label(keyword),
            "reserved keyword is not a valid label: {keyword}"
        );
        assert!(is_reserved_keyword(keyword));
    }
    for required in [
        "cogx", "cog", "official", "steam", "admin", "local", "built-in", "cogx-run", "net",
        "github", "mount",
    ] {
        assert!(
            RESERVED_KEYWORDS.contains(&required),
            "missing reserved keyword: {required}"
        );
    }
    assert!(is_reserved_keyword("steam-community"));
    assert!(is_reserved_keyword("admin-team"));
    assert!(is_reserved_keyword("cog-steam"));
    assert!(!is_reserved_keyword("steampunk"));
    assert!(!is_reserved_keyword("my-admin"));
    assert!(!is_reserved_keyword("mo7"));
}

// 覆盖：未来短源 ID 注册校验拦截保留词、哈希来源前缀与 cog- 前缀，当前解析器仍不接受未注册短名。
#[test]
fn short_source_id_validation_blocks_reserved_and_cog_prefix() -> anyhow::Result<()> {
    for valid in ["mo7", "my-source-1", "a"] {
        SourceId::validate_short_registered(valid)?;
    }
    let too_long = "a".repeat(SourceId::SHORT_MAX_LEN + 1);
    let invalid = [
        "",
        "Steam",
        "-a",
        "a-",
        "a_b",
        "cog-mo7",
        "cogx-run",
        "official",
        "steam-x",
        "admin",
        "net",
        "github",
        "mount-abc",
        "built-in",
        too_long.as_str(),
    ];
    for value in invalid {
        assert!(
            SourceId::validate_short_registered(value).is_err(),
            "should reject {value}"
        );
    }
    // 注册通道未开放：普通解析仍只接受固定保留来源与哈希来源。
    assert!(SourceId::parse("mo7").is_err());
    assert!(SourceId::parse("cog-mo7").is_err());
    Ok(())
}

// 覆盖：运行形态序列化为小写文本，未知值反序列化失败。
#[test]
fn plugin_mode_serializes_lowercase() -> anyhow::Result<()> {
    assert_eq!(PluginMode::Dock, PluginMode::default());
    assert_eq!(serde_json::to_string(&PluginMode::Dock)?, "\"dock\"");
    assert_eq!(serde_json::to_string(&PluginMode::Solo)?, "\"solo\"");
    assert_eq!(
        serde_json::from_str::<PluginMode>("\"dock\"")?,
        PluginMode::Dock
    );
    assert!(serde_json::from_str::<PluginMode>("\"other\"").is_err());
    Ok(())
}

// 覆盖：事件名统一转小写，长度与允许字符集受校验。
#[test]
fn event_name_normalizes_and_validates() -> anyhow::Result<()> {
    let event = EventName::parse("Focus-Done_1")?;
    assert_eq!(event.as_str(), "focus-done_1");
    // 宿主推送事件用 `<域>.<名词>`，点号合法。
    assert_eq!(
        EventName::parse("theme.links_changed")?.as_str(),
        "theme.links_changed"
    );
    let max_len = "a".repeat(EventName::MAX_LEN);
    assert!(EventName::parse(&max_len).is_ok());

    let invalid = ["", "a b", "a/b", "工具"].as_slice();
    for value in invalid {
        assert!(EventName::parse(value).is_err(), "should reject {value}");
    }
    let too_long = "a".repeat(EventName::MAX_LEN + 1);
    assert!(EventName::parse(&too_long).is_err());
    Ok(())
}

// 覆盖：保留事件名可解析但不能通过 emit 发出。
#[test]
fn event_name_protects_reserved_names() -> anyhow::Result<()> {
    for reserved in EventName::RESERVED {
        let event = EventName::parse(reserved)?;
        assert!(event.is_reserved());
        assert!(EventName::parse_for_emit(reserved).is_err());
    }
    let event = EventName::parse_for_emit("Focus-Done")?;
    assert_eq!(event.as_str(), "focus-done");
    Ok(())
}

// 覆盖：事件名 JSON 往返统一为小写。
#[test]
fn event_name_round_trips_through_json() -> anyhow::Result<()> {
    let event = EventName::parse("My-Event")?;
    let json = serde_json::to_string(&event)?;
    assert_eq!(json, "\"my-event\"");
    let parsed: EventName = serde_json::from_str("\"My-Event\"")?;
    assert_eq!(parsed.as_str(), "my-event");
    Ok(())
}
