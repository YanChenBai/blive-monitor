//! 画面纹理的大小: 按视频比例放进窗格, 不带黑边
//!
//! 纹理带黑边时, 拖动窗格的过程中 Rune 会连黑边一起缩放, 画面看起来停在原来的大小

/// 把 `video` 比例的画面放进 `area` 里, 返回占用的像素大小
///
/// 还不知道视频大小时 (宽或高为 0) 直接用 `area`; 结果至少 1×1
pub(super) fn fitted(video: (u32, u32), area: (u32, u32)) -> (u32, u32) {
    let (video_width, video_height) = video;
    if video_width == 0 || video_height == 0 {
        return area;
    }

    let (area_width, area_height) = area;
    // 用整数交叉相乘比较, 不受浮点误差影响
    let is_wider_than_area = u64::from(video_width) * u64::from(area_height)
        > u64::from(area_width) * u64::from(video_height);

    if is_wider_than_area {
        let height = scale(area_width, video_height, video_width);
        (area_width.max(1), height)
    } else {
        let width = scale(area_height, video_width, video_height);
        (width, area_height.max(1))
    }
}

/// `value * numerator / denominator`, 四舍五入, 至少为 1
fn scale(value: u32, numerator: u32, denominator: u32) -> u32 {
    let product = u64::from(value) * u64::from(numerator);
    let rounded = (product + u64::from(denominator) / 2) / u64::from(denominator);

    u32::try_from(rounded).unwrap_or(u32::MAX).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_video_uses_the_whole_area() {
        assert_eq!(fitted((0, 0), (800, 600)), (800, 600));
    }

    #[test]
    fn wide_video_in_a_tall_area_keeps_the_full_width() {
        assert_eq!(fitted((1920, 1080), (800, 800)), (800, 450));
    }

    #[test]
    fn tall_video_in_a_wide_area_keeps_the_full_height() {
        assert_eq!(fitted((1080, 1920), (1600, 900)), (506, 900));
    }

    #[test]
    fn same_ratio_fills_the_area() {
        assert_eq!(fitted((1920, 1080), (1280, 720)), (1280, 720));
    }

    #[test]
    fn tiny_area_still_gets_one_pixel() {
        assert_eq!(fitted((1920, 1080), (1, 1)), (1, 1));
    }
}
