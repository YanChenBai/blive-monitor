use std::iter;

use pinyin::{PinyinMulti, ToPinyinMulti};

/// 可以用拼音匹配的文字
pub(crate) struct PhoneticText(Vec<Character>);

impl PhoneticText {
    /// 查出每个字的所有读音
    pub(crate) fn new(text: &str) -> Self {
        let characters = text
            .chars()
            .map(|literal| Character {
                literal,
                pronunciations: literal.to_pinyin_multi(),
            })
            .collect();

        Self(characters)
    }

    /// 查询能否匹配其中连续的几个字, 汉字 / 全拼 / 首字母可以混用
    pub(crate) fn matches(&self, query: &str) -> bool {
        let mut active = Vec::new();
        let mut next = Vec::new();
        let mut seen = vec![0; query.len() + 1];

        for (position, character) in self.0.iter().enumerate() {
            // 同一字后剩余的查询相同, 后续走法就相同; 每个位置只保留一份状态
            let step = position + 1;
            for remaining in iter::once(query).chain(active.drain(..)) {
                let continuations = character.continuations(remaining).flatten();
                for suffix in continuations {
                    if suffix.is_empty() {
                        return true;
                    }

                    if let Some(last_seen) = seen.get_mut(suffix.len())
                        && *last_seen != step
                    {
                        *last_seen = step;
                        next.push(suffix);
                    }
                }
            }

            std::mem::swap(&mut active, &mut next);
        }

        false
    }
}

/// 一个字和它的读音
struct Character {
    /// 原来的字
    literal: char,

    /// 所有读音, 不是汉字时为空
    pronunciations: Option<PinyinMulti>,
}

impl Character {
    /// 用这个字匹配查询的开头, 给出每种读法剩下的部分
    fn continuations<'a>(&self, remaining: &'a str) -> impl Iterator<Item = Option<&'a str>> {
        let literal = remaining.strip_prefix(self.literal);
        let readings = self
            .pronunciations
            .into_iter()
            .flatten()
            .flat_map(|pinyin| {
                let plain = pinyin.plain();
                let initial = plain
                    .chars()
                    .next()
                    .and_then(|initial| remaining.strip_prefix(initial));

                [remaining.strip_prefix(plain), initial]
            });

        iter::once(literal).chain(readings)
    }
}
