//! 醒目留言的配色, 按价格分档, 档位和颜色取自 B 站直播间

use blm_ui::theme;
use rune::Color;

/// 一档价格的配色
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Palette {
    /// 左边价格的底色, 浅色
    pub(super) badge: Color,

    /// 价格文字的颜色
    pub(super) price: Color,

    /// 留言内容的底色, 深色
    pub(super) body: Color,
}

/// 按价格选配色, 价格单位是元
pub(super) fn palette(price: u32) -> Palette {
    let (badge, price_color, body) = match price {
        2000.. => (0xffd8d8, 0xab1a32, 0xab1a32),
        1000.. => (0xffe7e4, 0xe54d4d, 0xe54d4d),
        500.. => (0xffead2, 0xc47a2c, 0xe09443),
        100.. => (0xfff1c5, 0xb38a10, 0xe2b52b),
        50.. => (0xdbfffd, 0x427d9e, 0x427d9e),
        _ => (0xedf5ff, 0x2a60b2, 0x2a60b2),
    };

    Palette {
        badge: theme::rgb(badge),
        price: theme::rgb(price_color),
        body: theme::rgb(body),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expensive_super_chat_uses_a_different_palette() {
        assert_ne!(palette(30), palette(1000));
    }

    #[test]
    fn prices_in_the_same_tier_share_a_palette() {
        assert_eq!(palette(100), palette(499));
    }
}
