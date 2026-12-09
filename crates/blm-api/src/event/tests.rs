use std::time::Duration;

use serde_json::Value;

use super::*;

/// 样例事件, 各测试按下标使用
fn events() -> Vec<Value> {
    serde_json::from_str(include_str!("../../tests/fixtures/events.json")).unwrap()
}

/// 命令名带后缀时也能识别, 并认出自己发的弹幕
#[test]
fn suffixed_command_marks_own_danmaku() {
    let event = parse(events()[0].to_string().as_bytes(), Some(11));
    assert!(
        matches!(event, Some(LiveEvent::Danmaku(danmaku)) if danmaku.is_self && danmaku.color == 0xFF_FF_FF)
    );
}

#[test]
fn emoticon_command_keeps_image() {
    let event = parse(events()[1].to_string().as_bytes(), None);
    assert!(
        matches!(event, Some(LiveEvent::Danmaku(danmaku)) if danmaku.emoticon_url.as_deref() == Some("https://example.invalid/emote"))
    );
}

/// 遇到不认识或不完整的事件时跳过, 后面的照常解析
#[test]
fn unknown_and_incomplete_commands_do_not_block_later_events() {
    let samples = events();
    let events: Vec<_> = [5, 6, 2, 3, 4]
        .into_iter()
        .filter_map(|index| parse(samples[index].to_string().as_bytes(), None))
        .collect();
    assert!(
        matches!(events.as_slice(), [LiveEvent::LiveStarted, LiveEvent::LiveEnded, LiveEvent::RoomChanged { title }] if title == "新标题")
    );
}

/// 发送者的 ID 被隐藏成 0 时, 不能和游客的 0 混淆
#[test]
fn hidden_sender_is_never_self_when_logged_out() {
    let body = br#"{"cmd":"DANMU_MSG","info":[[0,1,25,255],"x",[0]]}"#;
    assert!(matches!(parse(body, None), Some(LiveEvent::Danmaku(danmaku)) if !danmaku.is_self));
}

#[test]
fn inline_emoticons_keep_their_code_and_image() {
    let event = parse(events()[7].to_string().as_bytes(), None);
    let Some(LiveEvent::Danmaku(danmaku)) = event else {
        panic!("应该是弹幕");
    };
    assert_eq!(
        danmaku.inline_emoticons,
        vec![InlineEmoticon {
            code: "[dog]".to_owned(),
            image_url: "https://example.invalid/dog.png".to_owned(),
        }]
    );
}

#[test]
fn super_chat_has_price_text_and_duration() {
    let event = parse(events()[8].to_string().as_bytes(), None);
    assert_eq!(
        event,
        Some(LiveEvent::SuperChat(SuperChat {
            id: 42,
            user_name: "观众乙".to_owned(),
            avatar_url: "https://example.invalid/face.jpg".to_owned(),
            text: "主播加油".to_owned(),
            price: 50,
            duration: Duration::from_secs(120),
        }))
    );
}

#[test]
fn paid_gift_keeps_name_and_count() {
    let event = parse(events()[9].to_string().as_bytes(), None);
    assert_eq!(
        event,
        Some(LiveEvent::Gift(Gift {
            user_name: "观众丙".to_owned(),
            action: "投喂".to_owned(),
            gift_name: "小花花".to_owned(),
            count: 3,
            image_url: Some("https://example.invalid/flower.png".to_owned()),
            is_paid: true,
        }))
    );
}

#[test]
fn free_gift_is_marked_unpaid() {
    let event = parse(events()[10].to_string().as_bytes(), None);
    assert!(matches!(event, Some(LiveEvent::Gift(gift)) if !gift.is_paid));
}
