// 本模块单元测试：覆盖四种 Host 形态的解析与拒绝边界。

use super::HostRoute;
use super::parse_host;

// 覆盖：控制中心、dialog 子域、工作区域与四段插件域解析成功，Host 大小写不敏感。
#[test]
fn accepts_host_dialog_workspace_and_plugin_domains() -> anyhow::Result<()> {
    assert_eq!(
        parse_host("cogx.localhost:51234", 51234),
        Some(HostRoute::Control)
    );
    assert_eq!(
        parse_host("COGX.LOCALHOST", 51234),
        Some(HostRoute::Control)
    );
    assert_eq!(
        parse_host("dialog.cogx.localhost:51234", 51234),
        Some(HostRoute::Dialog)
    );
    assert_eq!(
        parse_host("DIALOG.COGX.LOCALHOST", 51234),
        Some(HostRoute::Dialog)
    );

    let workspace_route = parse_host("w-00.localhost:51234", 51234);
    match workspace_route {
        Some(HostRoute::WorkspaceHost {
            workspace_id,
            domain,
        }) => {
            assert_eq!(workspace_id.as_str(), "w-00");
            assert_eq!(domain, "w-00.localhost");
        }
        other => return Err(anyhow::anyhow!("unexpected route: {other:?}")),
    }

    let route = parse_host("pet.local.w-00.localhost:51234", 51234);
    match route {
        Some(HostRoute::Plugin {
            plugin_name,
            source,
            workspace_id,
            domain,
        }) => {
            assert_eq!(plugin_name.as_str(), "pet");
            assert_eq!(source.as_str(), "local");
            assert_eq!(workspace_id.as_str(), "w-00");
            assert_eq!(domain, "pet.local.w-00.localhost");
        }
        other => return Err(anyhow::anyhow!("unexpected route: {other:?}")),
    }
    Ok(())
}

// 覆盖：未知域、多余标签、端口不匹配、尾点与未启用来源都被拒。
#[test]
fn rejects_unknown_extra_and_mismatched_hosts() {
    let rejected = [
        "",
        "evil.example:51234",
        "pet.local.w-00.extra.localhost:51234",
        "x.pet.local.w-00.localhost:51234",
        "pet.local.w-00.localhost.evil.com:51234",
        "pet.local.w-00.localhost:51235",
        "pet.local.w-00.localhost:",
        "pet.official.w-00.localhost:51234",
        "pet.local.w-00.localhost:51234:99",
        "cogx.localhost.:51234",
        "x.cogx.localhost:51234",
        "dialog.cogx.localhost.extra:51234",
        "w-00.localhost.:51234",
        "not-a-workspace.localhost:51234",
    ];
    for value in rejected {
        assert!(parse_host(value, 51234).is_none(), "should reject {value}");
    }
    // HTTP Host 大小写不敏感，统一小写后再逐段校验
    assert!(parse_host("PET.local.w-00.localhost:51234", 51234).is_some());
    assert!(parse_host("W-00.LOCALHOST:51234", 51234).is_some());
}
