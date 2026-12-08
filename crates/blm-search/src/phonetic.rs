//! 逐字缓存读音，并在查询时合并到达同一位置的匹配分支。

use std::iter;

use pinyin::{PinyinMulti, ToPinyinMulti};

pub(crate) struct PhoneticText(Vec<Character>);

impl PhoneticText {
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

    pub(crate) fn matches(&self, query: &str) -> bool {
        let mut active = Vec::new();
        let mut next = Vec::new();
        let mut seen = vec![0; query.len() + 1];

        for (position, character) in self.0.iter().enumerate() {
            // 同一字后剩余的查询相同，后续走法就相同。每个位置只保留一份状态。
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

struct Character {
    literal: char,
    pronunciations: Option<PinyinMulti>,
}

impl Character {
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
