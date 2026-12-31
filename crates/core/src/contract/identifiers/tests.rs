// 本模块单元测试：通过 super 访问父模块私有实现。

use super::EventName;
use super::PluginId;
use super::PluginMode;
use super::PluginName;
use super::SourceId;
use super::WorkspaceId;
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
