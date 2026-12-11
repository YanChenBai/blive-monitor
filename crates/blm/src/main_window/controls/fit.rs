//! 窗格放不下全部控件时, 按重要程度去掉一些

use blm_ui::theme;

/// 窗格太窄时可以去掉的控件, 暂停和发弹幕一直保留
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Optional {
    /// 开播时长
    Time,

    /// 清晰度
    Quality,

    /// 刷新, 右键菜单里也有
    Refresh,

    /// 弹幕开关
    Danmaku,

    /// 音量
    Volume,
}

/// 放不下时去掉的顺序, 越靠前越不重要
const DROP_ORDER: [Optional; 5] = [
    Optional::Time,
    Optional::Quality,
    Optional::Refresh,
    Optional::Danmaku,
    Optional::Volume,
];

/// 控件里宽度不固定的部分
pub(super) struct Sizes {
    /// 开播时长的宽度, 不显示时为空
    pub(super) time: Option<f32>,

    /// 清晰度按钮的宽度, 还没有清晰度时为空
    pub(super) quality: Option<f32>,

    /// 右边胶囊里有发弹幕按钮
    pub(super) has_compose: bool,

    /// 胶囊和窗格边缘, 以及胶囊之间的距离
    pub(super) margin: f32,
}

/// 宽 `width` 的窗格里能放下的可选控件
///
/// 按 [`DROP_ORDER`] 一个个去掉, 直到放得下; 全去掉也放不下时只留必需的
pub(super) fn kept(width: f32, sizes: &Sizes) -> Vec<Optional> {
    let mut kept: Vec<Optional> = DROP_ORDER
        .into_iter()
        .filter(|part| match part {
            Optional::Time => sizes.time.is_some(),
            Optional::Quality => sizes.quality.is_some(),
            _ => true,
        })
        .collect();

    for part in DROP_ORDER {
        if required_width(&kept, sizes) <= width {
            break;
        }
        kept.retain(|kept| *kept != part);
    }

    kept
}

/// 刷新, 弹幕开关和音量都还在, 只去掉了时长或清晰度
pub(super) fn keeps_essentials(kept: &[Optional]) -> bool {
    [Optional::Refresh, Optional::Danmaku, Optional::Volume]
        .iter()
        .all(|part| kept.contains(part))
}

/// 显示 `kept` 时控制条需要的宽度
fn required_width(kept: &[Optional], sizes: &Sizes) -> f32 {
    let has = |part: Optional| kept.contains(&part);
    let button = theme::ICON_BUTTON;

    let mut left_count = 1_usize;
    let mut left_sum = button;
    if has(Optional::Refresh) {
        left_count += 1;
        left_sum += button;
    }
    if let Some(time) = sizes.time.filter(|_| has(Optional::Time)) {
        left_count += 1;
        left_sum += time;
    }

    let mut right_count = 0_usize;
    let mut right_sum = 0.0;
    if sizes.has_compose {
        right_count += 1;
        right_sum += button;
    }
    if has(Optional::Volume) {
        right_count += 1;
        right_sum += button;
    }
    if has(Optional::Danmaku) {
        right_count += 1;
        right_sum += button;
    }
    if let Some(quality) = sizes.quality.filter(|_| has(Optional::Quality)) {
        right_count += 1;
        right_sum += quality;
    }

    // 两边的边距, 加上两个胶囊和中间空白之间的间隔
    sizes.margin * 5.0 + capsule_width(left_count, left_sum) + capsule_width(right_count, right_sum)
}

/// 装着 `count` 个、总宽 `sum` 的控件的胶囊有多宽, 没有控件时不显示
fn capsule_width(count: usize, sum: f32) -> f32 {
    if count == 0 {
        return 0.0;
    }

    let gaps = (count - 1) as f32 * theme::CAPSULE_GAP;

    sum + gaps + theme::CAPSULE_PADDING * 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 有时长和清晰度的窗格
    fn sizes() -> Sizes {
        Sizes {
            time: Some(70.0),
            quality: Some(50.0),
            has_compose: true,
            margin: 10.0,
        }
    }

    #[test]
    fn wide_pane_keeps_everything() {
        assert_eq!(kept(1000.0, &sizes()).len(), 5);
    }

    #[test]
    fn time_goes_first() {
        let all = required_width(&DROP_ORDER, &sizes());
        assert!(!kept(all - 1.0, &sizes()).contains(&Optional::Time));
    }

    #[test]
    fn quality_goes_before_refresh() {
        let without_time = required_width(&DROP_ORDER[1..], &sizes());
        let kept = kept(without_time - 1.0, &sizes());
        assert!(!kept.contains(&Optional::Quality) && kept.contains(&Optional::Refresh));
    }

    #[test]
    fn tiny_pane_keeps_only_the_essentials() {
        assert!(kept(0.0, &sizes()).is_empty());
    }

    #[test]
    fn losing_only_time_and_quality_keeps_essentials() {
        let kept = [Optional::Refresh, Optional::Danmaku, Optional::Volume];
        assert!(keeps_essentials(&kept));
    }

    #[test]
    fn losing_refresh_does_not_keep_essentials() {
        let kept = [Optional::Danmaku, Optional::Volume];
        assert!(!keeps_essentials(&kept));
    }

    #[test]
    fn kept_controls_fit_the_pane() {
        let width = 200.0;
        assert!(required_width(&kept(width, &sizes()), &sizes()) <= width);
    }
}
