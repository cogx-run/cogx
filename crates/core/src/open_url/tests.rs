// openUrl 目标解析单元测试：覆盖 http/https 与非法输入。

use super::OpenUrlTarget;
use super::parse_open_url_target;
use crate::contract::ErrorCode;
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

// 覆盖：空串、其它协议（含旧 settings 深链）、缺主机与空白字符全部拒绝。
#[test]
fn rejects_non_http_open_url_targets() -> anyhow::Result<()> {
    let rejected = [
        "",
        "  ",
        "cogx.run",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "cogx://settings/open?workspace=w-00&plugin=local.demo&panel=permissions",
        "cogx://workspace/open?workspace=w-00",
        "http://",
        "https:///path",
        "https://example.com/a b",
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
