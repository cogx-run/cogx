// 本模块单元测试：覆盖宿主域与四段插件域的解析与拒绝边界。

use super::HostRoute;
use super::parse_host;

// 覆盖：宿主域与插件域解析成功，Host 大小写不敏感。
#[test]
fn accepts_host_and_plugin_domains() -> anyhow::Result<()> {
    assert_eq!(
        parse_host("cogx.localhost:51234", 51234),
        Some(HostRoute::Host)
    );
    assert_eq!(parse_host("COGX.LOCALHOST", 51234), Some(HostRoute::Host));

    let route = parse_host("pet.local.w-00.localhost:51234", 51234);
    match route {
        Some(HostRoute::Plugin {
            plugin_name,
            source,
            workspace_id,
            domain,
            mirror,
        }) => {
            assert_eq!(plugin_name.as_str(), "pet");
            assert_eq!(source.as_str(), "local");
            assert_eq!(workspace_id.as_str(), "w-00");
            assert_eq!(domain, "pet.local.w-00.localhost");
            assert!(!mirror);
        }
        other => return Err(anyhow::anyhow!("unexpected route: {other:?}")),
    }
    // 壁纸镜像域：带显示器短 ID 与 mirror 段，解析后标记为镜像。
    match parse_host(
        "pet.local.w-00.display1-1920x1080.mirror.localhost:51234",
        51234,
    ) {
        Some(HostRoute::Plugin {
            plugin_name,
            source,
            workspace_id,
            domain,
            mirror,
        }) => {
            assert_eq!(plugin_name.as_str(), "pet");
            assert_eq!(source.as_str(), "local");
            assert_eq!(workspace_id.as_str(), "w-00");
            assert_eq!(domain, "pet.local.w-00.display1-1920x1080.mirror.localhost");
            assert!(mirror);
        }
        other => return Err(anyhow::anyhow!("unexpected wallpaper route: {other:?}")),
    }
    // 保留来源同样按标签规则解析，是否真正有实例由后续查表决定。
    match parse_host("pet.official.w-00.localhost:51234", 51234) {
        Some(HostRoute::Plugin {
            plugin_name,
            source,
            workspace_id,
            ..
        }) => {
            assert_eq!(plugin_name.as_str(), "pet");
            assert_eq!(source.as_str(), "official");
            assert_eq!(workspace_id.as_str(), "w-00");
        }
        other => return Err(anyhow::anyhow!("unexpected route: {other:?}")),
    }
    Ok(())
}

// 覆盖：旧宿主子域、工作区域域、未知域、多余标签与端口不匹配全部拒绝。
#[test]
fn rejects_retired_host_and_invalid_domains() {
    let rejected = [
        "",
        "evil.example:51234",
        "dialog.cogx.localhost:51234",
        "w-00.localhost:51234",
        "dock.w-00.localhost:51234",
        "p-00.w-00.localhost:51234",
        "weblet.cogx.localhost:51234",
        "pet.local.w-00.extra.localhost:51234",
        "pet.local.w-00.display_1.mirror.localhost:51234",
        "pet.local.w-00.mirror.localhost:51234",
        "pet.local.w-00.-bad.mirror.localhost:51234",
        "x.pet.local.w-00.localhost:51234",
        "pet.local.w-00.localhost.evil.com:51234",
        "pet.local.w-00.localhost:51235",
        "pet.local.w-00.localhost:",
        "pet.unknown.w-00.localhost:51234",
        "pet.local.w-00.localhost:51234:99",
        "cogx.localhost.:51234",
        "x.cogx.localhost:51234",
    ];
    for value in rejected {
        assert!(parse_host(value, 51234).is_none(), "should reject {value}");
    }
    // HTTP Host 大小写不敏感，统一小写后再逐段校验
    assert!(parse_host("PET.local.w-00.localhost:51234", 51234).is_some());
}
