use std::collections::VecDeque;
use std::time::Duration;

/// 行数上限, 更大的值按它计算
const MAX_ROWS: u8 = 10;

/// 字号下限, 更小的值按它计算
const MIN_FONT_SIZE: f32 = 12.0;

/// 字号上限, 更大的值按它计算
const MAX_FONT_SIZE: f32 = 36.0;

/// 第一行距窗格顶部的像素数
const TOP_MARGIN: f32 = 10.0;

/// 行高相对字号的倍数
const LINE_HEIGHT_FACTOR: f32 = 1.4;

/// 相邻两行之间的像素数
const ROW_GAP: f32 = 5.0;

/// 弹幕轨道的视口和滚动参数
#[derive(Clone, Copy)]
pub struct TrackOptions {
    /// 窗格宽度, 单位为像素
    pub width: f32,

    /// 窗格高度, 单位为像素
    pub height: f32,

    /// 期望行数, 范围为 `1..=10`
    pub rows: u8,

    /// 字号, 范围为 `12.0..=36.0`, 单位为像素
    pub font_size: f32,

    /// 每秒移动的像素数
    ///
    /// 所有弹幕一样快, 不随窗格宽度和弹幕长短变化, 大小窗格并排时看起来一致
    pub speed: f32,
}

/// 新弹幕被放入的行及其纵坐标
pub struct Placement {
    /// 从零开始的行号
    pub row: u8,

    /// 弹幕顶边距窗格顶部的像素数
    pub top: f32,

    /// 从右侧进入到完全离开左侧所用的时间, 由宽度和速度算出
    pub duration: Duration,
}

/// 一条弹幕在当前帧的位置及其内容引用
pub struct VisibleItem<'a, T> {
    /// 调用方入轨时传入的内容
    pub item: &'a T,

    /// 弹幕左边缘距窗格左边缘的像素数, 可以为负数
    pub left: f32,

    /// 弹幕顶边距窗格顶部的像素数
    pub top: f32,
}

/// 管理单个窗格的弹幕轨道, 使用调用方提供的时间推进
pub struct Track<T> {
    /// 每行正在移动的弹幕, 按进入的先后排列
    rows: [VecDeque<Entry<T>>; MAX_ROWS as usize],

    /// 当前使用的行数, 窗格放不下时少于设置的行数
    row_count: u8,

    /// 一行加行距的像素高度
    row_height: f32,

    /// 窗格的像素宽度, 无效时为 0
    width: f64,

    /// 新弹幕每秒移动的像素数, 无效时为 0
    speed: f64,

    /// 已经推进到的时间, 只在清空时归零
    now: Duration,
}

impl<T> Track<T> {
    /// 按给定的窗格尺寸创建空轨道
    #[must_use]
    pub fn new(options: TrackOptions) -> Self {
        let mut track = Self {
            rows: Default::default(),
            row_count: 0,
            row_height: 0.0,
            width: 0.0,
            speed: 0.0,
            now: Duration::ZERO,
        };
        track.resize(options);
        track
    }

    /// 从第一行开始寻找不会重叠的位置, 放不下时丢弃弹幕并返回 `None`
    ///
    /// `text_width` 是弹幕的实测宽度, 单位为像素, 必须为有限正数
    pub fn push(&mut self, now: Duration, text_width: f32, item: T) -> Option<Placement> {
        self.advance(now);
        if self.width == 0.0 || self.speed == 0.0 || !text_width.is_finite() || text_width <= 0.0 {
            return None;
        }

        let text_width = f64::from(text_width);
        let duration_seconds = (self.width + text_width) / self.speed;
        let duration = Duration::from_secs_f64(duration_seconds);
        let time_to_left = self.width / self.speed;
        let now = self.now;
        let width = self.width;

        for (row, entries) in (0..self.row_count).zip(&mut self.rows) {
            // 同行弹幕始终按入轨顺序离开, 直线运动只需检查当前和前一条离开时的间距
            if let Some(previous) = entries.back() {
                let remaining = previous.remaining(now).as_secs_f64();
                let right = (previous.start_width + previous.text_width)
                    * (remaining / previous.duration_seconds);
                if right > width || remaining > time_to_left {
                    continue;
                }
            }

            entries.push_back(Entry {
                item,
                started_at: now,
                duration,
                duration_seconds,
                start_width: width,
                text_width,
            });
            return Some(Placement {
                row,
                top: row_top(row, self.row_height),
                duration,
            });
        }

        None
    }

    /// 清掉已离开的弹幕, 按行借用当前帧的内容和坐标, 不分配临时容器
    pub fn visible(&mut self, now: Duration) -> impl Iterator<Item = VisibleItem<'_, T>> {
        self.advance(now);

        let now = self.now;
        let width = self.width;
        let row_height = self.row_height;
        let visible_rows = if width > 0.0 { self.row_count } else { 0 };
        (0..visible_rows)
            .zip(&self.rows)
            .flat_map(move |(row, entries)| {
                let top = row_top(row, row_height);
                entries.iter().filter_map(move |entry| {
                    let elapsed = now.saturating_sub(entry.started_at).as_secs_f64();
                    let progress = elapsed / entry.duration_seconds;
                    let left = entry.start_width * (1.0 - progress) - entry.text_width * progress;

                    (left <= width).then_some(VisibleItem {
                        item: &entry.item,
                        left: left as f32,
                        top,
                    })
                })
            })
    }

    /// 更新视口并清除放不下的行
    ///
    /// 保留下来的弹幕沿原横向轨迹移动, 避免缩放时跳动或重叠; 裁剪范围和行位置立即更新, 原有弹幕继续使用入轨时的实测宽度和速度
    pub fn resize(&mut self, options: TrackOptions) {
        let font_size = if options.font_size.is_nan() {
            MIN_FONT_SIZE
        } else {
            options.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
        };
        let row_height = font_size * LINE_HEIGHT_FACTOR + ROW_GAP;
        let requested_rows = options.rows.clamp(1, MAX_ROWS);
        let row_count = (0..requested_rows)
            .take_while(|&row| row_top(row, row_height) + row_height <= options.height)
            .count();

        for entries in self.rows.iter_mut().skip(row_count) {
            entries.clear();
        }

        self.row_count = row_count as u8;
        self.row_height = row_height;
        self.width = if options.width.is_finite() {
            f64::from(options.width.max(0.0))
        } else {
            0.0
        };
        self.speed = if options.speed.is_finite() {
            f64::from(options.speed.max(0.0))
        } else {
            0.0
        };
    }

    /// 清空所有弹幕, 并允许下一条弹幕从新的时间基准开始
    pub fn clear(&mut self) {
        for entries in &mut self.rows {
            entries.clear();
        }

        self.now = Duration::ZERO;
    }

    /// 判断轨道是否还有尚未清理的弹幕
    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(VecDeque::is_empty)
    }

    /// 推进到 `now`, 并清掉已经离开的弹幕
    fn advance(&mut self, now: Duration) {
        // 回退时停在最后一帧, 避免弹幕逆向移动或已经清掉的弹幕重新出现
        self.now = self.now.max(now);

        for entries in self.rows.iter_mut().take(self.row_count.into()) {
            while entries
                .front()
                .is_some_and(|entry| entry.remaining(self.now).is_zero())
            {
                entries.pop_front();
            }
        }
    }
}

/// 一条正在移动的弹幕, 保留进入时的尺寸和速度
struct Entry<T> {
    /// 调用方传入的内容
    item: T,

    /// 进入的时间
    started_at: Duration,

    /// 穿过窗格的时间
    duration: Duration,

    /// 以秒表示的 `duration`, 避免每帧换算
    duration_seconds: f64,

    /// 进入时的窗格宽度, 之后窗格变化也按它计算速度
    start_width: f64,

    /// 文字的像素宽度
    text_width: f64,
}

impl<T> Entry<T> {
    /// 距离完全离开还有多久, 已经离开时为 0
    fn remaining(&self, now: Duration) -> Duration {
        self.duration
            .saturating_sub(now.saturating_sub(self.started_at))
    }
}

/// 某一行顶边距窗格顶部的像素数
fn row_top(row: u8, row_height: f32) -> f32 {
    TOP_MARGIN + f32::from(row) * row_height
}

#[cfg(test)]
mod tests;
