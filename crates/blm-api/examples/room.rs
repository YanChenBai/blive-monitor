//! 以游客身份查看一个直播间: 信息, 清晰度和 30 秒弹幕
//!
//! 只读, 不发送任何内容
//!
//! 用法: `cargo run -p blm-api --example room -- <房间号>`

use std::error::Error;
use std::time::Duration;

use blm_api::{Client, LiveEvent};
use tracing::info;

/// 接收弹幕多久后结束
const LISTEN_TIME: Duration = Duration::from_secs(30);

/// 依次试用不需要登录的接口, 参数是房间号
#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().init();

    let id = std::env::args().nth(1).ok_or("需要一个房间号")?.parse()?;
    let client = Client::new(None)?;

    let room = client.room(id).await?;
    info!(room.id, room.short_id, room.name, room.title, room.is_live);

    let statuses = client.live_statuses(&[room.user_id]).await?;
    info!(is_same = statuses == [room.clone()], "批量查询");

    let streams = client.streams(room.id, None).await?;
    info!(current = ?streams.current, options = ?streams.options, urls = streams.urls.len());

    let mut connection = client.connect(room.id).await?;
    info!("弹幕已连接");

    let listening = async {
        while let Some(event) = connection.next().await {
            match event? {
                LiveEvent::Danmaku(danmaku) => info!(danmaku.text, danmaku.emoticon_url),
                event => info!(?event),
            }
        }

        Ok::<_, blm_api::ApiError>(())
    };

    match tokio::time::timeout(LISTEN_TIME, listening).await {
        Ok(result) => result?,
        Err(_) => info!("结束"),
    }

    Ok(())
}
