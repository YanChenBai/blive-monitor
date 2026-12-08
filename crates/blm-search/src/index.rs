//! 缓存文档的搜索字段，并按匹配等级返回调用方提供的键。

use std::borrow::Cow;

use crate::phonetic::PhoneticText;
use crate::{Target, parse_target};

/// 一个可搜索条目的字段和直播状态。
pub struct Document {
    /// 靠前的字段在匹配等级和直播状态相同时优先。
    pub texts: Vec<String>,

    /// 同一个条目的房间号、短号或 BV 号。
    pub identifiers: Vec<String>,

    /// 条目是否正在直播。
    pub is_live: bool,
}

/// 保存文字、拼音和号码的内存索引。
pub struct Index<K> {
    entries: Vec<Entry<K>>,
}

impl<K> Index<K> {
    /// 创建空索引。
    pub fn new() -> Self {
        Self::default()
    }

    /// 添加一个文档，并缓存其文字和逐字拼音。
    pub fn insert(&mut self, key: K, document: Document) {
        let texts = document.texts.iter().map(|text| Text::new(text)).collect();
        let identifiers = document
            .identifiers
            .into_iter()
            .map(|identifier| normalize_identifier(parse_target(&identifier)).unwrap_or(identifier))
            .collect();

        self.entries.push(Entry {
            key,
            texts,
            identifiers,
            is_live: document.is_live,
        });
    }

    /// 清空索引中的所有条目。
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// 查找匹配所有查询词的条目，按匹配程度和直播状态排序。
    ///
    /// 空查询返回全部条目，直播中的在前，各组内保持插入顺序。
    pub fn search(&self, query: &str) -> Vec<&K> {
        let terms: Vec<_> = query.split_whitespace().map(Term::new).collect();
        let mut matches: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(position, entry)| {
                let (kind, field) = entry.score(&terms)?;
                Some(((kind, !entry.is_live, field, position), &entry.key))
            })
            .collect();

        matches.sort_unstable_by_key(|(rank, _)| *rank);
        matches.into_iter().map(|(_, key)| key).collect()
    }
}

impl<K> Default for Index<K> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MatchKind {
    Identifier,
    TextStart,
    TextContains,
    Phonetic,
}

struct Entry<K> {
    key: K,
    texts: Vec<Text>,
    identifiers: Vec<String>,
    is_live: bool,
}

impl<K> Entry<K> {
    fn score(&self, terms: &[Term<'_>]) -> Option<(MatchKind, usize)> {
        // 多词查询按最弱的命中排序，避免一个强命中掩盖其他词的匹配质量。
        terms
            .iter()
            .try_fold((MatchKind::Identifier, 0), |weakest, term| {
                Some(weakest.max(self.match_term(term)?))
            })
    }

    fn match_term(&self, term: &Term<'_>) -> Option<(MatchKind, usize)> {
        if self
            .identifiers
            .iter()
            .any(|value| value == &term.identifier)
        {
            return Some((MatchKind::Identifier, 0));
        }

        let text = term.text.as_deref()?;
        let mut contained = None;

        for (field, candidate) in self.texts.iter().enumerate() {
            if candidate.lowercase.starts_with(text) {
                return Some((MatchKind::TextStart, field));
            }

            if contained.is_none() && candidate.lowercase.contains(text) {
                contained = Some((MatchKind::TextContains, field));
            }
        }

        contained.or_else(|| {
            self.texts
                .iter()
                .position(|candidate| candidate.phonetic.matches(text))
                .map(|field| (MatchKind::Phonetic, field))
        })
    }
}

struct Text {
    lowercase: String,
    phonetic: PhoneticText,
}

impl Text {
    fn new(text: &str) -> Self {
        let lowercase = text.to_lowercase();
        let phonetic = PhoneticText::new(&lowercase);

        Self {
            lowercase,
            phonetic,
        }
    }
}

struct Term<'a> {
    identifier: Cow<'a, str>,
    text: Option<String>,
}

impl<'a> Term<'a> {
    fn new(term: &'a str) -> Self {
        let identifier = normalize_identifier(parse_target(term));
        // 链接指向特定内容，避免把相同号码恰好出现在标题里的条目也列出来。
        let is_link = identifier.is_some() && term.contains('/');

        Self {
            identifier: identifier.map_or(Cow::Borrowed(term), Cow::Owned),
            text: (!is_link).then(|| term.to_lowercase()),
        }
    }
}

fn normalize_identifier(target: Option<Target>) -> Option<String> {
    match target? {
        Target::Room(number) => Some(number.to_string()),
        Target::Video(number) => Some(number),
    }
}
