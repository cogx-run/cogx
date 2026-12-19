// openUrl 目标解析单元测试：覆盖 http/https、settings 深链与非法输入。

use super::OpenUrlTarget;
use super::SettingsPanel;
use super::parse_open_url_target;
use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use crate::test_support::error_code;

// 覆盖：http/https 外链原样保留。
#[test]
fn accepts_http_and_https_urls() -> anyhow::Result<()> {
    assert_eq!(
        parse_open_url_target("https://cogx.run/docs?x=1")?,
        OpenUrlTarget::External("https://cogx.run/docs?x=1".to_string())
    );
    assert_eq!(
        parse_open_url_target("  http://example.com  ")?,
        OpenUrlTarget::External("http://example.com".to_string())
    );
    Ok(())
}

// 覆盖：cogx://settings/open 解析出工作区、插件与面板。
#[test]
fn parses_settings_open_target() -> anyhow::Result<()> {
    let target = parse_open_url_target(
        "cogx://settings/open?workspace=w-01&plugin=local.demo&panel=permissions",
    )?;
    assert_eq!(
        target,
        OpenUrlTarget::Settings {
            workspace_id: WorkspaceId::parse("w-01")?,
            plugin_id: PluginId::parse("local.demo")?,
            panel: SettingsPanel::Permissions,
        }
    );
    let config = parse_open_url_target(
        "cogx://settings/open?workspace=w-00&plugin=local.demo&panel=config",
    )?;
    assert_eq!(
        config,
        OpenUrlTarget::Settings {
            workspace_id: WorkspaceId::parse("w-00")?,
            plugin_id: PluginId::parse("local.demo")?,
            panel: SettingsPanel::Config,
        }
    );
    Ok(())
}

// 覆盖：空串、其它协议、缺主机、未知深链与非法参数全部拒绝。
#[test]
fn rejects_invalid_open_url_targets() -> anyhow::Result<()> {
    let rejected = [
        "",
        "  ",
        "cogx.run",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "http://",
        "https:///path",
        "https://example.com/a b",
        "cogx://settings/open",
        "cogx://settings/open?workspace=w-00&plugin=local.demo",
        "cogx://settings/open?workspace=w-00&plugin=local.demo&panel=permissions&extra=1",
        "cogx://settings/open?workspace=bad&plugin=local.demo&panel=config",
        "cogx://settings/open?workspace=w-00&plugin=bad&panel=config",
        "cogx://settings/open?workspace=w-00&plugin=local.demo&panel=other",
        "cogx://workspace/open?workspace=w-00",
    ];
    for value in rejected {
        let result = parse_open_url_target(value);
        let error = match result {
            Ok(_) => anyhow::bail!("should reject openUrl: {value}"),
            Err(error) => error,
        };
        assert_eq!(
            error_code(&error),
            Some(ErrorCode::InvalidArgument),
            "unexpected error for {value}"
        );
    }
    Ok(())
}
