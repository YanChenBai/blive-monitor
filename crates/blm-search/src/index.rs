use std::borrow::Cow;

use crate::phonetic::{PhoneticText, SearchScratch};
use crate::{Target, parse_target};

/// 一个可搜索条目的字段和直播状态
pub struct Document {
    /// 靠前的字段在匹配等级和直播状态相同时优先
    pub texts: Vec<String>,

    /// 同一个条目的房间号, 短号或 BV 号
    pub identifiers: Vec<String>,

    /// 条目是否正在直播
    pub is_live: bool,
}

/// 保存文字, 拼音和号码的内存索引
pub struct Index<K> {
    /// 按添加顺序保存的条目
    entries: Vec<Entry<K>>,
}

impl<K> Index<K> {
    /// 创建空索引
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 添加一个文档, 并缓存其文字和逐字拼音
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

    /// 清空索引中的所有条目
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// 查找匹配所有查询词的条目, 按匹配程度和直播状态排序
    ///
    /// 空查询返回全部条目, 直播中的在前, 各组内保持插入顺序
    pub fn search(&self, query: &str) -> Vec<&K> {
        let terms: Vec<_> = query.split_whitespace().map(Term::new).collect();
        if terms.is_empty() {
            let mut ordered = Vec::with_capacity(self.entries.len());
            ordered.extend(
                self.entries
                    .iter()
                    .filter(|entry| entry.is_live)
                    .map(|entry| &entry.key),
            );
            ordered.extend(
                self.entries
                    .iter()
                    .filter(|entry| !entry.is_live)
                    .map(|entry| &entry.key),
            );
            return ordered;
        }

        let mut scratch = SearchScratch::new();
        let mut matches: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(position, entry)| {
                let (kind, field) = entry.score(&terms, &mut scratch)?;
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

/// 命中的方式, 越靠前排序越靠前
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MatchKind {
    /// 号码完全一致
    Identifier,

    /// 从文字开头匹配
    TextStart,

    /// 匹配文字中间的部分
    TextContains,

    /// 只有拼音匹配
    Phonetic,
}

/// 准备好匹配数据的条目
struct Entry<K> {
    /// 调用方的标识, 搜索时原样返回
    key: K,

    /// 可以搜索的文字, 越靠前越优先
    texts: Vec<Text>,

    /// 可以精确匹配的号码
    identifiers: Vec<String>,

    /// 是否正在直播, 同级时排在前面
    is_live: bool,
}

impl<K> Entry<K> {
    /// 所有词都命中时返回排序依据, 越小越靠前
    fn score(&self, terms: &[Term<'_>], scratch: &mut SearchScratch) -> Option<(MatchKind, usize)> {
        // 多词查询按最弱的命中排序, 避免一个强命中掩盖其他词的匹配质量
        terms
            .iter()
            .try_fold((MatchKind::Identifier, 0), |weakest, term| {
                Some(weakest.max(self.match_term(term, scratch)?))
            })
    }

    /// 一个词最好的命中方式, 以及命中的是第几段文字
    fn match_term(
        &self,
        term: &Term<'_>,
        scratch: &mut SearchScratch,
    ) -> Option<(MatchKind, usize)> {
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
                .position(|candidate| candidate.phonetic.matches(text, scratch))
                .map(|field| (MatchKind::Phonetic, field))
        })
    }
}

/// 一段文字和它的拼音
struct Text {
    /// 转成小写的文字, 匹配时不区分大小写
    lowercase: String,

    /// 每个字的读音
    phonetic: PhoneticText,
}

impl Text {
    /// 预先计算匹配需要的数据
    fn new(text: &str) -> Self {
        let lowercase = text.to_lowercase();
        let phonetic = PhoneticText::new(&lowercase);

        Self {
            lowercase,
            phonetic,
        }
    }
}

/// 查询里用空格分开的一个词
struct Term<'a> {
    /// 统一写法后的号码
    identifier: Cow<'a, str>,

    /// 小写的文字, 链接只按号码匹配时为空
    text: Option<String>,
}

impl<'a> Term<'a> {
    /// 解析一个词, 识别其中的号码和链接
    fn new(term: &'a str) -> Self {
        let identifier = normalize_identifier(parse_target(term));
        // 链接指向特定内容, 避免把相同号码恰好出现在标题里的条目也列出来
        let is_link = identifier.is_some() && term.contains('/');

        Self {
            identifier: identifier.map_or(Cow::Borrowed(term), Cow::Owned),
            text: (!is_link).then(|| term.to_lowercase()),
        }
    }
}

/// 把号码统一成索引里的写法
fn normalize_identifier(target: Option<Target>) -> Option<String> {
    match target? {
        Target::Room(number) => Some(number.to_string()),
        Target::Video(number) => Some(number),
    }
}
