// 时间工具单元测试：覆盖当前时间与耗时边界计算。

use super::elapsed_ms_since;
use super::now_unix_ms;

// 覆盖：当前 Unix 毫秒时间戳为正数。
#[test]
fn now_unix_ms_returns_positive_timestamp() {
    assert!(now_unix_ms() > 0);
}

// 覆盖：起始时间在未来或极大时耗时为 0，过去时间正常计算。
#[test]
fn elapsed_ms_since_handles_future_and_past_boundaries() {
    let now = now_unix_ms();
    assert_eq!(elapsed_ms_since(now + 10_000), 0);
    assert_eq!(elapsed_ms_since(i64::MAX), 0);
    assert!(elapsed_ms_since(now - 5_000) >= 5_000);
}
