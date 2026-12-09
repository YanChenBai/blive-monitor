use std::ops::RangeInclusive;

use blm_api::Quality;
use serde::{Deserialize, Serialize};

use crate::accounts::AccountId;

/// 音量的上限, 更大会破音
pub(crate) const MAX_VOLUME: u8 = 100;

/// 弹幕行数的范围
pub(crate) const DANMAKU_ROWS: RangeInclusive<u8> = 1..=10;

/// 弹幕字号的范围, 单位是逻辑像素
pub(crate) const DANMAKU_FONT_SIZE: RangeInclusive<f32> = 12.0..=36.0;

/// 创建直播时使用, 关闭后仍要记住的设置
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LiveSettings {
    /// 音量, `0..=100`
    pub(crate) volume: u8,

    /// 是否静音, 取消后回到原来的音量
    pub(crate) is_muted: bool,

    /// 用户选过的清晰度, 空表示按窗格大小决定
    pub(crate) quality: Option<Quality>,

    /// 弹幕的显示设置
    pub(crate) danmaku: DanmakuSettings,

    /// 在这个直播间发弹幕用的账号, 空表示用默认账号
    pub(crate) sender: Option<AccountId>,
}

impl LiveSettings {
    /// 把读取到的数值限制在有效范围内, 数据库可能被手动改过
    pub(crate) fn normalized(mut self) -> Self {
        self.volume = self.volume.min(MAX_VOLUME);
        self.danmaku.rows = self
            .danmaku
            .rows
            .clamp(*DANMAKU_ROWS.start(), *DANMAKU_ROWS.end());
        self.danmaku.font_size = self
            .danmaku
            .font_size
            .clamp(*DANMAKU_FONT_SIZE.start(), *DANMAKU_FONT_SIZE.end());

        self
    }
}

impl Default for LiveSettings {
    fn default() -> Self {
        Self {
            volume: 50,
            is_muted: false,
            quality: None,
            danmaku: DanmakuSettings::default(),
            sender: None,
        }
    }
}

/// 总音量, 按比例影响所有直播, 不改变它们各自的音量
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct MasterVolume {
    /// 音量, 静音时也保留
    volume: u8,

    /// 是否全部静音
    is_muted: bool,
}

impl MasterVolume {
    /// 实际的总音量, 静音时是 0
    pub(crate) fn level(self) -> u8 {
        if self.is_muted { 0 } else { self.volume }
    }

    /// 设置总音量并取消静音
    pub(crate) fn set(&mut self, volume: u8) {
        self.volume = volume.min(MAX_VOLUME);
        self.is_muted = false;
    }

    /// 全部静音, 或者恢复原来的音量
    pub(crate) fn toggle_muted(&mut self) {
        self.is_muted = !self.is_muted;
    }

    /// 按总音量换算一个直播的音量
    #[expect(clippy::cast_possible_truncation, reason = "结果不超过原来的音量")]
    pub(crate) fn scale(self, volume: u8) -> u8 {
        let maximum = u16::from(MAX_VOLUME);
        let scaled = u16::from(volume) * u16::from(self.level().min(MAX_VOLUME));

        ((scaled + maximum / 2) / maximum) as u8
    }

    /// 把读取到的数值限制在有效范围内, 数据库可能被手动改过
    pub(crate) fn normalized(mut self) -> Self {
        self.volume = self.volume.min(MAX_VOLUME);

        self
    }
}

impl Default for MasterVolume {
    fn default() -> Self {
        Self {
            volume: MAX_VOLUME,
            is_muted: false,
        }
    }
}

/// 弹幕的显示设置
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct DanmakuSettings {
    /// 是否显示弹幕
    pub(crate) is_visible: bool,

    /// 行数, 范围见 [`DANMAKU_ROWS`]
    pub(crate) rows: u8,

    /// 字号, 范围见 [`DANMAKU_FONT_SIZE`]
    pub(crate) font_size: f32,
}

impl Default for DanmakuSettings {
    fn default() -> Self {
        Self {
            is_visible: true,
            rows: 3,
            font_size: 14.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_volume_scales_proportionally() {
        let mut master = MasterVolume::default();
        assert_eq!(master.scale(80), 80);
        master.set(50);
        assert_eq!(master.scale(80), 40);
    }

    #[test]
    fn muted_master_silences_everything_and_restores_the_level() {
        let mut master = MasterVolume::default();
        master.set(50);
        master.toggle_muted();
        assert_eq!(master.scale(80), 0);
        master.toggle_muted();
        assert_eq!(master.scale(80), 40);
    }

    /// 超出范围的音量, 行数和字号都改成最近的有效值
    #[test]
    fn normalized_settings_stay_within_range() {
        let settings = LiveSettings {
            volume: 255,
            danmaku: DanmakuSettings {
                is_visible: true,
                rows: 0,
                font_size: 100.0,
            },
            ..LiveSettings::default()
        };

        let settings = settings.normalized();

        assert_eq!(
            (
                settings.volume,
                settings.danmaku.rows,
                settings.danmaku.font_size
            ),
            (100, 1, 36.0)
        );
    }
}
