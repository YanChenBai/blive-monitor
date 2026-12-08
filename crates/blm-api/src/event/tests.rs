//! 用小样本检查弹幕命令和容错。

use serde_json::Value;

use super::*;

fn events() -> Vec<Value> {
    serde_json::from_str(include_str!("../../tests/fixtures/events.json")).unwrap()
}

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

#[test]
fn hidden_sender_is_never_self_when_logged_out() {
    let body = br#"{"cmd":"DANMU_MSG","info":[[0,1,25,255],"x",[0]]}"#;
    assert!(matches!(parse(body, None), Some(LiveEvent::Danmaku(danmaku)) if !danmaku.is_self));
}
