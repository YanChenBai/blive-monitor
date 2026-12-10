//! 图标, SVG 文件在 `assets/icons`

use rune::Icon;

/// 为每个 SVG 文件生成一个图标
macro_rules! icons {
    ($($(#[$doc:meta])* $name:ident = $file:literal;)*) => {
        $(
            $(#[$doc])*
            pub static $name: Icon =
                Icon::svg($file, include_str!(concat!("../assets/icons/", $file, ".svg")));
        )*
    };
}

icons! {
    /// 展开
    CHEVRON_RIGHT = "chevron-right";

    /// 选中
    CHECK = "check";

    /// 窗格页
    PANES = "panes";

    /// 直播间页
    ROOMS = "rooms";

    /// 搜索
    SEARCH = "search";

    /// 调音台
    MIXER = "mixer";

    /// 窗格布局
    LAYOUT = "layout";

    /// 添加
    PLUS = "plus";

    /// 关闭
    CLOSE = "close";

    /// 删除
    TRASH = "trash";

    /// 更多, 放不下的按钮收在里面
    MORE = "more";

    /// 写弹幕
    COMPOSE = "compose";

    /// 发送
    SEND = "send";

    /// 最小化
    MINIMIZE = "minimize";

    /// 最大化
    MAXIMIZE = "maximize";

    /// 置顶
    PIN = "pin";

    /// 独占整个窗口
    EXPAND = "expand";

    /// 独立窗口
    EXTERNAL = "external";

    /// 暂停
    PAUSE = "pause";

    /// 播放
    PLAY = "play";

    /// 刷新
    REFRESH = "refresh";

    /// 音量
    VOLUME = "volume";

    /// 静音
    VOLUME_OFF = "volume-off";

    /// 弹幕
    DANMAKU = "danmaku";

    /// 表情
    EMOTICON = "emoticon";

    /// 向左
    ARROW_LEFT = "arrow-left";

    /// 向右
    ARROW_RIGHT = "arrow-right";

    /// 向上
    ARROW_UP = "arrow-up";

    /// 向下
    ARROW_DOWN = "arrow-down";

    /// 账号
    USER = "user";

    /// 退出账号
    LOG_OUT = "log-out";
}
