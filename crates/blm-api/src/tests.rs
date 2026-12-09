use serde_json::Value;

use crate::account::Account;
use crate::connection::Gateway;
use crate::emoticon::EmoticonResponse;
use crate::response::decode;
use crate::room::{Anchor, FollowedPage, RoomDetails, Statuses};
use crate::sending::{DanmakuLimit, check_sent};
use crate::stream::PlayResponse;
use crate::wbi::KeyResponse;
use crate::{ApiError, Credential, Quality};

/// 读取一份编造的接口响应
fn fixture(name: &str) -> String {
    let all: Value = serde_json::from_str(include_str!("../tests/fixtures/http.json")).unwrap();
    all[name].to_string()
}

#[test]
fn account_response_maps_profile() {
    let account: Account = decode(&fixture("account")).unwrap();
    assert_eq!((account.id, account.name.as_str()), (11, "示例账号"));
}

#[test]
fn room_response_uses_canonical_id_and_anchor() {
    let details: RoomDetails = decode(&fixture("room")).unwrap();
    let anchor: Anchor = decode(&fixture("anchor")).unwrap();
    let room = details.with_anchor(anchor);
    assert_eq!(
        (room.id, room.short_id, room.name.as_str()),
        (123, Some(1), "示例主播")
    );
    assert!(room.is_live);
}

/// 结果按请求的顺序排列, 没有直播间的用户跳过
#[test]
fn statuses_preserve_request_order_and_skip_missing() {
    let statuses: Statuses = decode(&fixture("statuses")).unwrap();
    let rooms = statuses.ordered(&[12, 11]);
    assert_eq!(rooms.len(), 1);
    assert!(!rooms[0].is_live);
}

#[test]
fn followed_page_keeps_only_live_rooms() {
    let page: FollowedPage = decode(&fixture("followed")).unwrap();
    let (rooms, has_more) = page.into_live_rooms(1);
    assert!(!has_more);
    assert_eq!(rooms.iter().map(|room| room.id).collect::<Vec<_>>(), [123]);
}

#[test]
fn streams_prefer_flv_and_expose_supported_qualities() {
    let response: PlayResponse = decode(&fixture("streams")).unwrap();
    let streams = response.into_streams();
    assert_eq!(streams.current, Quality(150));
    assert_eq!(
        streams
            .options
            .iter()
            .map(|option| option.quality)
            .collect::<Vec<_>>(),
        [Quality(150), Quality(80)]
    );
    assert_eq!(
        streams.urls,
        [
            "https://example.invalid/first?a=1",
            "https://backup.invalid/first",
            "https://example.invalid/second?a=1"
        ]
    );
}

/// 没有开播时接口返回 0 或负数, 都当作没有开播时间
#[test]
fn stream_start_time_is_missing_when_not_positive() {
    let started_at = [1_700_000_000, 0, -62_170_012_800_i64].map(|time| {
        let json = serde_json::json!({ "live_time": time, "playurl_info": null });
        let response: PlayResponse = serde_json::from_value(json).unwrap();

        response.into_streams().started_at
    });
    assert_eq!(started_at, [Some(1_700_000_000), None, None]);
}

#[test]
fn offline_stream_response_has_no_urls() {
    let response: PlayResponse = decode(&fixture("offline")).unwrap();
    assert!(response.into_streams().urls.is_empty());
}

#[test]
fn emoticon_response_preserves_availability() {
    let response: EmoticonResponse = decode(&fixture("emoticons")).unwrap();
    assert_eq!(response.data[0].emoticons[0].id, "test_1");
    assert!(response.data[0].emoticons[0].is_available);
    assert!(!response.data[0].emoticons[1].is_available);
}

#[test]
fn emoticon_package_keeps_recently_used_emoticons() {
    let response: EmoticonResponse = decode(&fixture("emoticons")).unwrap();
    assert_eq!(response.data[0].recently_used[0].id, "test_2");
}

#[test]
fn null_emoticon_lists_are_empty() {
    let response: EmoticonResponse = decode(&fixture("emoticons")).unwrap();
    assert!(response.data[1].recently_used.is_empty());
}

/// 封面地址和别处的图片一样可能是 http, 统一换成 https
#[test]
fn emoticon_package_cover_uses_https() {
    let response: EmoticonResponse = decode(&fixture("emoticons")).unwrap();
    assert_eq!(response.data[0].cover_url, "https://example.invalid/cover");
}

#[test]
fn limit_uses_account_room_configuration() {
    let limit: DanmakuLimit = decode(&fixture("limit")).unwrap();
    assert_eq!(limit.length(), 30);
}

/// 发送成功时 `data` 是空数组而不是对象, 不能当成错误
#[test]
fn send_accepts_empty_array_data() {
    check_sent(&fixture("sent")).unwrap();
}

/// 失败时 `data` 的类型不同, 必须先检查状态码
#[test]
fn rejects_error_before_decoding_success_data() {
    assert!(
        matches!(decode::<Account>(&fixture("rejected")), Err(ApiError::Rejected {code:42, message}) if message == "示例拒绝")
    );
}

#[test]
fn rejects_with_secondary_message_when_primary_is_empty() {
    assert!(
        matches!(decode::<Account>(&fixture("secondary_message")), Err(ApiError::Rejected {code:43, message}) if message == "示例失败")
    );
}

/// 游客的响应状态码表示未登录, 但仍然包含签名密钥
#[test]
fn guest_nav_exposes_keys_even_when_not_logged_in() {
    let keys = KeyResponse::decode(&fixture("nav")).unwrap();
    assert_eq!(keys.len(), 32);
}

#[test]
fn gateway_accepts_only_secure_bilibili_hosts() {
    let gateway: Gateway = decode(&fixture("gateway")).unwrap();
    assert_eq!(
        gateway.endpoint().unwrap(),
        "wss://broadcastlv.chat.bilibili.com:443/sub"
    );
    let gateway: Gateway = decode(r#"{"code":0,"data":{"token":"sample","host_list":[{"host":"bilibili.com.example.invalid","wss_port":443}]}}"#).unwrap();
    assert!(gateway.endpoint().is_err());
}

#[test]
fn credential_debug_hides_all_values() {
    let credential = Credential::parse(
        "SESSDATA=sample-session; bili_jct=sample-csrf; DedeUserID=678901; extra=sample-extra",
    )
    .unwrap();
    let debug = format!("{credential:?}");
    assert_eq!(credential.user_id(), 678901);
    for value in ["sample-session", "sample-csrf", "678901", "sample-extra"] {
        assert!(!debug.contains(value));
    }
}

#[test]
fn credential_rejects_missing_required_fields() {
    for value in [
        "SESSDATA=x; DedeUserID=1",
        "bili_jct=x; DedeUserID=1",
        "SESSDATA=x; bili_jct=x",
    ] {
        assert!(matches!(
            Credential::parse(value),
            Err(ApiError::InvalidCredential)
        ));
    }
}

/// 状态码为 0 但 `message` 有标记时, 弹幕其实被屏蔽了
#[test]
fn send_reports_message_hidden_by_filter() {
    let result = check_sent(r#"{"code":0,"data":[],"message":"f","msg":"f"}"#);
    assert!(matches!(result, Err(ApiError::Rejected { code: 0, message }) if !message.is_empty()));
}

/// 都没有直播间时接口返回空数组而不是对象
#[test]
fn statuses_accept_empty_list_when_nobody_has_a_room() {
    let statuses: Statuses = decode(r#"{"code":0,"data":[]}"#).unwrap();
    assert!(statuses.ordered(&[11]).is_empty());
}

/// 正在直播的排在前面, 所以出现未开播的就不用再翻页
#[test]
fn followed_page_continues_only_while_every_room_is_live() {
    let page: FollowedPage = decode(&fixture("followed_all_live")).unwrap();
    assert!(page.into_live_rooms(1).1);
    let page: FollowedPage = decode(&fixture("followed_all_live")).unwrap();
    assert!(!page.into_live_rooms(2).1);
}

/// 清晰度不同的备用地址不能留下, 否则切换时画质会变
#[test]
fn streams_drop_backups_with_another_quality() {
    let mut body: Value = serde_json::from_str(&fixture("streams")).unwrap();
    body["data"]["playurl_info"]["playurl"]["stream"][0]["format"][0]["codec"][0]["current_qn"] =
        80.into();
    let response: PlayResponse = decode(&body.to_string()).unwrap();
    assert_eq!(response.into_streams().urls.len(), 2);
}

#[test]
fn image_urls_use_https() {
    for url in ["http://example.invalid/a", "//example.invalid/a"] {
        let body = format!(r#"{{"code":0,"data":{{"mid":1,"uname":"示例","face":"{url}"}}}}"#);
        let account: Account = decode(&body).unwrap();
        assert_eq!(account.avatar_url, "https://example.invalid/a");
    }
}

#[test]
fn expired_login_is_reported_as_not_logged_in() {
    let result = decode::<Account>(r#"{"code":-101,"message":"账号未登录"}"#);
    assert!(matches!(result, Err(ApiError::NotLoggedIn)));
}

/// cookie 里的换行可能插入新的请求头, 必须拒绝
#[test]
fn credential_rejects_line_breaks() {
    let result = Credential::parse(
        "SESSDATA=x; bili_jct=y; DedeUserID=1
Host: example.invalid",
    );
    assert!(matches!(result, Err(ApiError::InvalidCredential)));
}
