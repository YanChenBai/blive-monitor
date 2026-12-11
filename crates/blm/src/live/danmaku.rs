//! 从右向左飞过画面的弹幕: 文字, 小表情, 大表情, 礼物和醒目留言

mod segments;
mod super_chat;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use blm_api::{Danmaku, Gift, SuperChat};
use blm_danmaku::{Track, TrackOptions};
use blm_ui::theme;
use rune::text::measure;
use rune::{Color, Easing, El, LoopSpec, SurfaceFit, TextStyle, el, row, text};

use self::segments::Segment;
use super::DanmakuSettings;
use crate::pictures::Pictures;

/// 弹幕每秒移动的逻辑像素数
///
/// 所有窗格用同一个速度, 并排的大小窗格里弹幕一样快; 大约是原来 9 秒穿过 1080 宽窗格的速度
const SPEED: f32 = 140.0;

/// 飞完之后再留这么久才删除
///
/// 动画按界面的时钟走, 界面忙的时候会比系统时间慢; 按系统时间准时删除,
/// 慢下来的弹幕会在半路突然消失. 飞完的弹幕停在画面左边外面, 多留一会看不见
const LINGER: Duration = Duration::from_secs(5);

/// 弹幕之间的空隙, 算在前一条的宽度里
const GAP: f32 = 16.0;

/// 弹幕的字重, 粗体在画面上更清楚
const FONT_WEIGHT: f32 = 700.0;

/// 小表情的边长是字号的几倍, 和文字一样高
const EMOTICON_SCALE: f32 = 1.3;

/// 大表情的边长是字号的几倍
const STICKER_SCALE: f32 = 1.8;

/// 大表情最大的边长; 字号调大时不跟着无限变大, 免得盖住画面
const MAX_STICKER: f32 = 44.0;

/// 礼物和醒目留言里文字两边的空白
const PADDING: f32 = 10.0;

/// 醒目留言里文字上下的空白, 让色块比普通弹幕醒目
const SUPER_CHAT_PADDING_Y: f32 = 4.0;

/// 礼物图片的边长是字号的几倍
const GIFT_SCALE: f32 = 1.8;

/// 礼物图片和数量之间的距离
const GIFT_GAP: f32 = 4.0;

/// 礼物文字的颜色, 和 B 站礼物消息的金色相近
const GIFT_COLOR: Color = theme::rgb(0xffd36b);

/// 排布弹幕并生成元素
///
/// 动画交给 Rune, 飞行期间不需要刷新界面状态
pub(crate) struct DanmakuLayer {
    /// 当前的显示设置
    settings: DanmakuSettings,

    /// 窗格的宽度
    width: f32,

    /// 窗格的高度
    height: f32,

    /// 决定每条弹幕放在哪一行
    track: Track<()>,

    /// 正在显示的弹幕, 按出现的先后排列
    flying: VecDeque<Flying>,

    /// 弹幕时间的起点
    epoch: Instant,

    /// 下一条弹幕的标识
    next_id: u64,
}

/// 一条正在移动的弹幕
struct Flying {
    /// 预先格式化的元素稳定标识, 避免每帧重绘重复分配
    key: String,

    /// 显示的内容
    content: Content,

    /// 文字的颜色
    color: Color,

    /// 是不是当前账号发的
    is_self: bool,

    /// 出现时的字体, 之后修改设置不影响它
    style: TextStyle,

    /// 距窗格顶部的距离
    top: f32,

    /// 内容的宽度, 包括后面的空隙
    width: f32,

    /// 出现时的窗格宽度
    ///
    /// 窗格变化后仍按它运动, 避免跳动
    pane_width: f32,

    /// 从右侧出现到完全离开左侧的时间
    duration: Duration,

    /// 可以删除的时间, 从 `epoch` 算起
    expires_at: Duration,
}

/// 弹幕的内容
enum Content {
    /// 文字, 可能夹着小表情
    Text(Vec<Segment>),

    /// 单独的大表情, 图片地址
    Sticker(String),

    /// 有图片的礼物, 只显示图片和数量
    Gift {
        /// 礼物的图片地址
        image_url: String,

        /// 送了几个
        count: u32,
    },

    /// 事件里没有图片的礼物, 用文字说明
    GiftLabel(String),

    /// 醒目留言, 不显示留言的人
    SuperChat {
        /// 价格, 单位是元
        price: u32,

        /// 留言内容
        text: String,
    },
}

impl DanmakuLayer {
    /// 创建空的弹幕层, 知道窗格大小之前不显示弹幕
    pub(crate) fn new(settings: DanmakuSettings) -> Self {
        Self {
            settings,
            width: 0.0,
            height: 0.0,
            track: Track::new(track_options(settings, 0.0, 0.0)),
            flying: VecDeque::new(),
            epoch: Instant::now(),
            next_id: 0,
        }
    }

    /// 当前的显示设置
    pub(crate) fn settings(&self) -> DanmakuSettings {
        self.settings
    }

    /// 修改设置, 隐藏时立即清空
    pub(crate) fn set_settings(&mut self, settings: DanmakuSettings) {
        self.settings = settings;
        self.rearrange();

        if !settings.is_visible {
            self.flying.clear();
            self.track.clear();
            self.epoch = Instant::now();
        }
    }

    /// 窗格大小改变, 单位是逻辑像素
    pub(crate) fn resize(&mut self, width: f32, height: f32) {
        (self.width, self.height) = (width, height);
        self.rearrange();
    }

    /// 加入一条弹幕, 放不下或已隐藏时丢弃并返回 `false`
    pub(crate) fn push(&mut self, danmaku: Danmaku) -> bool {
        let content = match danmaku.emoticon_url {
            Some(url) => Content::Sticker(url),
            None => Content::Text(segments::split(&danmaku.text, &danmaku.inline_emoticons)),
        };

        self.launch(content, theme::rgb(danmaku.color), danmaku.is_self)
    }

    /// 加入一条礼物消息, 放不下或已隐藏时丢弃并返回 `false`
    pub(crate) fn push_gift(&mut self, gift: &Gift) -> bool {
        let content = match &gift.image_url {
            Some(url) => Content::Gift {
                image_url: url.clone(),
                count: gift.count,
            },
            None => Content::GiftLabel(format!(
                "{} {} {} ×{}",
                gift.user_name, gift.action, gift.gift_name, gift.count
            )),
        };

        self.launch(content, GIFT_COLOR, false)
    }

    /// 加入一条醒目留言, 放不下或已隐藏时丢弃并返回 `false`
    pub(crate) fn push_super_chat(&mut self, chat: &SuperChat) -> bool {
        let content = Content::SuperChat {
            price: chat.price,
            text: chat.text.clone(),
        };

        self.launch(content, theme::FOREGROUND, false)
    }

    /// 清掉已经离开的弹幕, 避免长弹幕挡住后面已过期的短弹幕
    pub(crate) fn remove_expired(&mut self) {
        let now = self.epoch.elapsed();
        self.flying.retain(|flying| flying.expires_at > now);
    }

    /// 正在显示的弹幕, 不包括超出窗格底部或已过期的
    ///
    /// `pictures` 提供表情图片, 还没下载好的先留出位置
    pub(crate) fn view<'a>(
        &'a self,
        pictures: Option<&'a Pictures>,
    ) -> impl Iterator<Item = El> + 'a {
        let now = self.epoch.elapsed();
        self.flying
            .iter()
            .filter(move |flying| {
                flying.expires_at > now && flying.top + flying.style.size <= self.height
            })
            .map(move |flying| flying.view(pictures))
    }

    /// 弹幕里所有图片的地址, 收到后马上开始下载
    pub(crate) fn image_urls(danmaku: &Danmaku) -> impl Iterator<Item = &str> {
        let inline = danmaku
            .inline_emoticons
            .iter()
            .map(|emoticon| emoticon.image_url.as_str());

        danmaku.emoticon_url.as_deref().into_iter().chain(inline)
    }

    /// 排进轨道并开始飞, 放不下或已隐藏时丢弃并返回 `false`
    fn launch(&mut self, content: Content, color: Color, is_self: bool) -> bool {
        if !self.settings.is_visible {
            return false;
        }

        let now = self.epoch.elapsed();
        let style = TextStyle::new(self.settings.font_size, FONT_WEIGHT);
        let width = content_width(&content, style) + GAP;
        let Some(placement) = self.track.push(now, width, ()) else {
            return false;
        };

        self.flying.push_back(Flying {
            key: format!("danmaku/{}", self.next_id),
            content,
            color,
            is_self,
            style,
            top: placement.top,
            width,
            pane_width: self.width,
            duration: placement.duration,
            expires_at: now + placement.duration + LINGER,
        });
        self.next_id += 1;

        true
    }

    /// 按当前的设置和大小更新轨道
    fn rearrange(&mut self) {
        self.track
            .resize(track_options(self.settings, self.width, self.height));
    }
}

impl Flying {
    /// 从右向左移动的内容
    fn view(&self, pictures: Option<&Pictures>) -> El {
        // 滑动的距离以元素宽度为单位, 所以外层和窗格一样宽
        let end = -self.width / self.pane_width.max(1.0);
        let slide = LoopSpec::slide(self.duration.as_secs_f64(), [1.0, 0.0], [end, 0.0])
            .easing(Easing::LINEAR);

        let content = match &self.content {
            Content::Text(segments) => self.text_view(segments, pictures),
            Content::Sticker(url) => image(url, sticker_size(self.style), pictures),
            Content::Gift { image_url, count } => row()
                .items_center()
                .gap(GIFT_GAP)
                .child(image(image_url, self.style.size * GIFT_SCALE, pictures))
                .children((*count > 1).then(|| self.label(&count_label(*count)))),
            Content::GiftLabel(label) => row()
                .px(PADDING)
                .radius(self.style.size)
                .fill(Color::BLACK.alpha(0.35))
                .child(self.label(label)),
            Content::SuperChat { price, text } => self.super_chat_view(*price, text),
        };
        // 自己发的加下划线, 方便找到
        let content = if self.is_self {
            content.border_sides([0.0, 0.0, 1.5, 0.0], theme::FOREGROUND)
        } else {
            content
        };

        row()
            .key(self.key.as_str())
            .absolute(0.0, self.top)
            .w(self.pane_width)
            .a11y_hidden()
            .looping(slide)
            // 只飞一次: 一直循环的话, 界面追赶落下的时间时会绕回开头
            .loop_times(1)
            .child(content)
    }

    /// 文字和小表情排成一行
    fn text_view(&self, segments: &[Segment], pictures: Option<&Pictures>) -> El {
        let size = self.style.size * EMOTICON_SCALE;
        let children = segments.iter().map(|segment| match segment {
            Segment::Text(part) => self.label(part),
            Segment::Emoticon(url) => image(url, size, pictures),
        });

        row().items_center().children(children)
    }

    /// 醒目留言: 价格档位的底色, 左边是价格
    fn super_chat_view(&self, price: u32, content: &str) -> El {
        let palette = super_chat::palette(price);
        let badge = row()
            .h_full()
            .items_center()
            .px(PADDING)
            .py(SUPER_CHAT_PADDING_Y)
            .fill(palette.badge)
            .child(
                text(price_label(price))
                    .font(self.style)
                    .color(palette.price)
                    .nowrap(),
            );
        let message = text(content)
            .font(self.style)
            .color(Color::WHITE)
            .nowrap()
            .px(PADDING)
            .py(SUPER_CHAT_PADDING_Y);

        row()
            .items_center()
            .radius(self.style.size)
            .clip_rounded(self.style.size)
            .fill(palette.body)
            .child(badge)
            .child(message)
    }

    /// 带描边的一段文字, 在亮的画面上也看得清
    fn label(&self, content: &str) -> El {
        text(content)
            .font(self.style)
            .color(self.color)
            .text_stroke(1.5, Color::BLACK.alpha(0.7))
            .nowrap()
    }
}

/// 正方形的表情图片, 还没下载好时是空的
fn image(url: &str, size: f32, pictures: Option<&Pictures>) -> El {
    let frame = el().size(size, size);

    match pictures.and_then(|pictures| pictures.get(url)) {
        Some(pixels) => frame.pixels_fit(pixels, SurfaceFit::Fit),
        None => frame,
    }
}

/// 大表情的边长, 随字号变化, 但不超过上限
fn sticker_size(style: TextStyle) -> f32 {
    (style.size * STICKER_SCALE).min(MAX_STICKER)
}

/// 内容占的宽度, 不包括后面的空隙
fn content_width(content: &Content, style: TextStyle) -> f32 {
    let text_width = |content: &str| measure(content, &[], style, None).0;

    match content {
        Content::Text(segments) => segments
            .iter()
            .map(|segment| match segment {
                Segment::Text(part) => text_width(part),
                Segment::Emoticon(_) => style.size * EMOTICON_SCALE,
            })
            .sum(),
        Content::Sticker(_) => sticker_size(style),
        Content::Gift { count, .. } => {
            let count_width = if *count > 1 {
                GIFT_GAP + text_width(&count_label(*count))
            } else {
                0.0
            };
            style.size * GIFT_SCALE + count_width
        }
        Content::GiftLabel(label) => text_width(label) + PADDING * 2.0,
        Content::SuperChat { price, text } => {
            text_width(&price_label(*price)) + text_width(text) + PADDING * 4.0
        }
    }
}

/// 礼物的数量, 只有一个时不显示
fn count_label(count: u32) -> String {
    format!("×{count}")
}

/// 醒目留言左边的价格
fn price_label(price: u32) -> String {
    format!("￥{price}")
}

/// 轨道计算需要的参数
fn track_options(settings: DanmakuSettings, width: f32, height: f32) -> TrackOptions {
    TrackOptions {
        width,
        height,
        rows: settings.rows,
        font_size: settings.font_size,
        speed: SPEED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一条普通的白色弹幕
    fn danmaku(text: &str) -> Danmaku {
        Danmaku {
            text: text.to_owned(),
            color: 0x00FF_FFFF,
            emoticon_url: None,
            inline_emoticons: Vec::new(),
            is_self: false,
        }
    }

    #[test]
    fn hidden_layer_drops_danmaku() {
        let mut layer = DanmakuLayer::new(DanmakuSettings {
            is_visible: false,
            ..DanmakuSettings::default()
        });
        layer.resize(640.0, 360.0);
        layer.push(danmaku("你好"));
        assert_eq!(layer.view(None).count(), 0);
    }

    /// 同时到达的弹幕超过行数时, 多出来的丢弃
    #[test]
    fn simultaneous_danmaku_fill_only_the_configured_rows() {
        let mut layer = DanmakuLayer::new(DanmakuSettings::default());
        layer.resize(640.0, 360.0);
        for _ in 0..5 {
            layer.push(danmaku("你好"));
        }
        assert_eq!(layer.view(None).count(), 3);
    }

    #[test]
    fn sticker_is_as_wide_as_its_image() {
        let style = TextStyle::new(20.0, FONT_WEIGHT);
        let sticker = Content::Sticker("url".to_owned());
        assert_eq!(content_width(&sticker, style), 20.0 * STICKER_SCALE);
    }

    #[test]
    fn sticker_stops_growing_with_large_fonts() {
        let style = TextStyle::new(36.0, FONT_WEIGHT);
        assert_eq!(sticker_size(style), MAX_STICKER);
    }
}
