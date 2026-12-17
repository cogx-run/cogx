use super::elapsed_ms_since;
use super::now_unix_ms;

#[test]
fn now_unix_ms_returns_positive_timestamp() {
    assert!(now_unix_ms() > 0);
}

#[test]
fn elapsed_ms_since_handles_future_and_past_boundaries() {
    let now = now_unix_ms();
    assert_eq!(elapsed_ms_since(now + 10_000), 0);
    assert_eq!(elapsed_ms_since(i64::MAX), 0);
    assert!(elapsed_ms_since(now - 5_000) >= 5_000);
}
