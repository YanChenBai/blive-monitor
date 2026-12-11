//! 把带小表情的弹幕拆成文字和图片

use blm_api::InlineEmoticon;

/// 弹幕里的一段
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Segment {
    /// 文字
    Text(String),

    /// 小表情的图片地址
    Emoticon(String),
}

/// 按出现的顺序拆开; 没有小表情时整条是一段文字
///
/// 写法互相包含时优先匹配最长的, 例如 `[dog]` 和 `[dog_smile]`
pub(super) fn split(text: &str, emoticons: &[InlineEmoticon]) -> Vec<Segment> {
    if emoticons.is_empty() {
        return if text.is_empty() {
            Vec::new()
        } else {
            vec![Segment::Text(text.to_owned())]
        };
    }

    let mut segments = Vec::new();
    let mut plain = String::new();
    let mut rest = text;

    while let Some(character) = rest.chars().next() {
        let matched = emoticons
            .iter()
            .filter(|emoticon| !emoticon.code.is_empty())
            .filter_map(|emoticon| Some((emoticon, rest.strip_prefix(emoticon.code.as_str())?)))
            .max_by_key(|(emoticon, _)| emoticon.code.len());

        if let Some((emoticon, after)) = matched {
            if !plain.is_empty() {
                segments.push(Segment::Text(std::mem::take(&mut plain)));
            }
            segments.push(Segment::Emoticon(emoticon.image_url.clone()));
            rest = after;
            continue;
        }

        plain.push(character);
        rest = &rest[character.len_utf8()..];
    }

    if !plain.is_empty() {
        segments.push(Segment::Text(plain));
    }

    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 写法为 `code`, 图片地址为 `url` 的小表情
    fn emoticon(code: &str, url: &str) -> InlineEmoticon {
        InlineEmoticon {
            code: code.to_owned(),
            image_url: url.to_owned(),
        }
    }

    #[test]
    fn text_without_emoticons_is_one_segment() {
        assert_eq!(split("你好", &[]), vec![Segment::Text("你好".to_owned())]);
    }

    #[test]
    fn emoticon_between_text_splits_it() {
        let segments = split("早[dog]安", &[emoticon("[dog]", "d")]);
        assert_eq!(
            segments,
            vec![
                Segment::Text("早".to_owned()),
                Segment::Emoticon("d".to_owned()),
                Segment::Text("安".to_owned()),
            ]
        );
    }

    #[test]
    fn longest_code_wins_when_codes_overlap() {
        let emoticons = [emoticon("[dog]", "short"), emoticon("[dog]]", "long")];
        assert_eq!(
            split("[dog]]", &emoticons),
            vec![Segment::Emoticon("long".to_owned())]
        );
    }
}
