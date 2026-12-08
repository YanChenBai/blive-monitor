//! 用公开的签名示例检查参数排序与摘要。

use super::*;

#[test]
fn matches_public_wbi_example() {
    let key = mixin_key(
        "7cd084941338484aae1ad9425b84077c",
        "4932caff0ff746eab6f01bf08b70ac45",
    )
    .unwrap();
    let query = sign(
        &[("foo", "114"), ("bar", "514"), ("zab", "1919810")],
        1702204169,
        &key,
    );
    assert_eq!(
        query,
        "bar=514&foo=114&wts=1702204169&zab=1919810&w_rid=8f6f2b5b3d485fe1886cec6a0be8c5d4"
    );
}

#[test]
fn key_day_changes_at_beijing_midnight() {
    let midnight = 1_702_224_000;
    assert_eq!(key_day(midnight - 1) + 1, key_day(midnight));
}
