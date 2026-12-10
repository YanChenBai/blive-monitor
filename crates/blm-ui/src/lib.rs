//! 通用组件和主题, 不知道直播和 B 站
//!
//! 组件返回 [`rune::El`], 状态由调用方保存; 事件, 宽度, 占位文字等直接在返回值上用 Rune 自己的方法设置, 这里只统一外观, 键盘操作和动画

#![forbid(unsafe_code)]

pub mod icons;
pub mod theme;

mod avatar;
mod badge;
mod button;
mod capsule;
mod glass;
mod list;
mod live;
mod menu;
mod modal;
mod popover;
mod slider;
mod text_field;

pub use avatar::avatar;
pub use badge::badge;
pub use button::{ButtonKind, block_button, button, disabled, icon_button, pressable, selected};
pub use capsule::{capsule, capsule_button, capsule_column, capsule_text};
pub use glass::{Glass, glass, raised, sunken};
pub use list::{list_item, separator, setting_slider};
pub use live::live_indicator;
pub use menu::{menu_directions, menu_item, menu_panel, menu_separator};
pub use modal::{
    Origin, modal, modal_content_width, modal_from, modal_surface, modal_surface_from,
    modal_surface_width,
};
pub use popover::{context_popover, floating, popover, surface};
pub use slider::Slider;
pub use text_field::text_field;
