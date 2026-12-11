use std::iter;

use pinyin::{PinyinMulti, ToPinyinMulti};

/// 复用的拼音匹配缓冲, 避免对每个候选字段反复堆分配
pub(crate) struct SearchScratch {
    /// 当前位置前已经匹配到的字节偏移
    active: Vec<usize>,

    /// 下一个位置的候选偏移
    next: Vec<usize>,

    /// 每个偏移最近一次被访问的标记值
    seen: Vec<u32>,

    /// 每次匹配位置递增, 避免反复清零 `seen`
    generation: u32,
}

impl SearchScratch {
    /// 创建空缓冲
    pub(crate) fn new() -> Self {
        Self {
            active: Vec::new(),
            next: Vec::new(),
            seen: Vec::new(),
            generation: 0,
        }
    }

    /// 为下一次位置迭代分配新的访问标记, 溢出时整体清零
    fn next_generation(&mut self) -> u32 {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.seen.fill(0);
            self.generation = 1;
        }
        self.generation
    }
}

/// 可以用拼音匹配的文字
pub(crate) struct PhoneticText {
    /// 逐字和它的读音
    characters: Vec<Character>,

    /// 是否包含任何有拼音的汉字
    has_hanzi: bool,

    /// 文本中所有汉字拼音首字母和 ASCII 小写字母的位掩码 (`a..=z`)
    initial_mask: u32,
}

impl PhoneticText {
    /// 查出每个字的所有读音, 并预计算首字母位掩码
    pub(crate) fn new(text: &str) -> Self {
        let mut has_hanzi = false;
        let mut initial_mask = 0_u32;
        let characters = text
            .chars()
            .map(|literal| {
                let pronunciations = literal.to_pinyin_multi();
                if let Some(multi) = pronunciations {
                    has_hanzi = true;
                    for pinyin in multi {
                        if let Some(byte) = pinyin.plain().bytes().next() {
                            initial_mask |= ascii_letter_bit(byte);
                        }
                    }
                } else if literal.is_ascii() {
                    initial_mask |= ascii_letter_bit(literal as u8);
                }

                Character {
                    literal,
                    pronunciations,
                }
            })
            .collect();

        Self {
            characters,
            has_hanzi,
            initial_mask,
        }
    }

    /// 查询能否匹配其中连续的几个字, 汉字 / 全拼 / 首字母可以混用
    pub(crate) fn matches(&self, query: &str, scratch: &mut SearchScratch) -> bool {
        if !self.has_hanzi {
            // 不含汉字时只有字面匹配, 调用方已经检查过 `contains`
            return false;
        }

        let Some(&first_byte) = query.as_bytes().first() else {
            return true;
        };
        let bit = ascii_letter_bit(first_byte);
        if bit != 0 && self.initial_mask & bit == 0 {
            return false;
        }

        scratch.active.clear();
        scratch.next.clear();
        if scratch.seen.len() <= query.len() {
            scratch.seen.resize(query.len() + 1, 0);
        }

        for character in &self.characters {
            // 同一字后剩余的查询相同, 后续走法就相同; 每个位置只保留一份状态
            let step = scratch.next_generation();
            for offset in iter::once(0).chain(scratch.active.drain(..)) {
                let remaining = &query[offset..];
                for suffix in character.continuations(remaining).flatten() {
                    if suffix.is_empty() {
                        return true;
                    }

                    let next_offset = query.len() - suffix.len();
                    if let Some(last_seen) = scratch.seen.get_mut(next_offset)
                        && *last_seen != step
                    {
                        *last_seen = step;
                        scratch.next.push(next_offset);
                    }
                }
            }

            std::mem::swap(&mut scratch.active, &mut scratch.next);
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
        let starts_ascii_lower = remaining
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_lowercase);
        let pronunciations = starts_ascii_lower.then_some(self.pronunciations).flatten();
        let readings = pronunciations.into_iter().flatten().flat_map(|pinyin| {
            let plain = pinyin.plain();
            let initial = plain
                .as_bytes()
                .first()
                .and_then(|&byte| remaining.strip_prefix(char::from(byte)));

            [remaining.strip_prefix(plain), initial]
        });

        iter::once(literal).chain(readings)
    }
}

/// ASCII 小写字母对应的位掩码, 其他字节为 0
fn ascii_letter_bit(byte: u8) -> u32 {
    if byte.is_ascii_lowercase() {
        1_u32 << (byte - b'a')
    } else {
        0
    }
}
