use super::{Document, Index, Target, parse_target};

/// 用最少的参数创建条目
fn document(texts: &[&str], identifiers: &[&str], is_live: bool) -> Document {
    Document {
        texts: texts.iter().copied().map(str::to_owned).collect(),
        identifiers: identifiers.iter().copied().map(str::to_owned).collect(),
        is_live,
    }
}

#[test]
fn mixed_pinyin_matches_contiguous_characters() {
    let mut index = Index::new();
    index.insert(1, document(&["猫咖日常"], &[], false));

    for query in ["maokarichang", "mkrc", "maokrc", "猫krc", "MKRC", "咖日"] {
        assert_eq!(index.search(query), [&1], "{query}");
    }

    assert!(index.search("mkrx").is_empty());
}

#[test]
fn alternate_pronunciations_match() {
    let mut index = Index::new();
    index.insert(1, document(&["音乐电台"], &[], false));

    for query in ["yinyue", "yinle"] {
        assert_eq!(index.search(query), [&1], "{query}");
    }
}

/// 一个标题有很多多音字时, 仍能匹配并且不展开所有组合
#[test]
fn long_polyphonic_title_matches_without_expanding_combinations() {
    let title = "乐".repeat(4096);
    let tail = "重庆";
    let mut index = Index::new();
    index.insert(1, document(&[&format!("{title}{tail}")], &[], false));

    assert_eq!(index.search("leyuechongq"), [&1]);
    assert!(index.search("leyuechongx").is_empty());
}

/// 大量重复的首字母不会让匹配状态成倍增加
#[test]
fn repeated_ambiguous_initials_do_not_multiply_search_states() {
    let title = "行".repeat(4096);
    let query = format!("{}q", "h".repeat(128));
    let mut index = Index::new();
    index.insert(1, document(&[&title], &[], false));

    assert!(index.search(&query).is_empty());
}

/// 多个词可以分别命中不同的文字, 但缺一个都不算
#[test]
fn every_term_must_match_even_across_fields() {
    let mut index = Index::new();
    index.insert(1, document(&["音乐分组", "猫咖日常"], &[], false));
    index.insert(2, document(&["猫咖日常"], &[], false));

    assert_eq!(index.search("mkrc　分组"), [&1]);
}

/// 先比较命中方式, 再比较是否开播, 最后比较文字的先后
#[test]
fn ranking_prefers_match_kind_then_live_status_and_field_order() {
    let mut index = Index::new();
    index.insert(1, document(&["猫"], &[], true));
    index.insert(2, document(&["小MAO"], &[], true));
    index.insert(3, document(&["MAO日常"], &[], false));
    index.insert(4, document(&["标题", "MAO日常"], &[], true));
    index.insert(5, document(&["MAO日常"], &[], true));
    index.insert(6, document(&[], &["MAO"], false));

    assert_eq!(index.search("MAO"), [&6, &5, &4, &3, &2, &1]);
}

#[test]
fn room_number_and_short_number_find_one_entry() {
    let mut index = Index::new();
    index.insert(1, document(&[], &["5520", "789"], true));

    for query in ["5520", "789", "5520 789", "live.bilibili.com/h5/5520"] {
        assert_eq!(index.search(query), [&1], "{query}");
    }
}

#[test]
fn video_link_matches_by_number_in_a_multiword_query() {
    let mut index = Index::new();
    index.insert(1, document(&["猫咖"], &["BV1xx411c7mD"], false));
    index.insert(2, document(&[], &["BV1xx411c7mD"], false));

    assert_eq!(
        index.search("https://www.bilibili.com/video/bv1xx411c7mD/?p=2 猫咖"),
        [&1]
    );
}

/// 没有输入时列出全部, 开播的在前, 其余保持添加顺序
#[test]
fn blank_query_returns_live_first_and_preserves_insertion_order() {
    let mut index = Index::new();
    for (key, is_live) in [(1, false), (2, true), (3, true), (4, false)] {
        index.insert(key, document(&[], &[], is_live));
    }

    for query in ["", "　\t"] {
        assert_eq!(index.search(query), [&2, &3, &1, &4]);
    }
}

#[test]
fn emoji_can_match_literally() {
    let mut index = Index::new();
    index.insert(1, document(&["直播🐱"], &[], false));

    assert_eq!(index.search("🐱"), [&1]);
}

#[test]
fn clear_removes_indexed_entries() {
    let mut index = Index::new();
    index.insert(1, document(&["猫咖"], &[], false));
    index.clear();

    assert!(index.search("").is_empty());
}

#[test]
fn parse_target_accepts_room_numbers_and_live_links() {
    for input in [
        "5520",
        "https://live.bilibili.com/5520?x=1",
        "live.bilibili.com/5520?next=https://example.com/",
        "live.bilibili.com/h5/5520",
    ] {
        assert!(matches!(parse_target(input), Some(Target::Room(5520))));
    }
}

/// BV 号主体区分大小写, 只修正前缀
#[test]
fn parse_target_canonicalizes_only_the_bv_prefix() {
    for input in [
        "BV1xx411c7mD",
        "bV1xx411c7mD",
        "https://www.bilibili.com/video/bv1xx411c7mD/?p=2",
    ] {
        let target = parse_target(input);
        assert!(matches!(target, Some(Target::Video(number)) if number == "BV1xx411c7mD"));
    }
}

#[test]
fn parse_target_rejects_unrecognized_or_malformed_targets() {
    for input in [
        "",
        "🐱",
        "+5520",
        "18446744073709551616",
        "BV1xx411c7m",
        "https://evil.com/live.bilibili.com/5520",
        "https://live.bilibili.com.evil.com/5520",
        "https://live.bilibili.com@evil.com/5520",
    ] {
        assert!(parse_target(input).is_none(), "{input}");
    }
}
