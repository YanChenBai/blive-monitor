use std::time::Duration;

use blm_api::{ApiError, Client, Quality};

use super::{LiveId, LiveMessage};
use crate::background::{Message, Outbox};

/// 第一次重试之前等待多久, 之后每次加倍
const FIRST_RETRY: Duration = Duration::from_secs(2);

/// 重试间隔的上限
const LONGEST_RETRY: Duration = Duration::from_secs(60);

/// 第 `attempt` 次失败后等多久再试, 从 0 开始, 每次翻倍
pub(super) fn retry_delay(attempt: u32) -> Duration {
    FIRST_RETRY
        .saturating_mul(2_u32.saturating_pow(attempt))
        .min(LONGEST_RETRY)
}

/// 一直运行: 查询直播间, 接收弹幕, 断开后重连
pub(super) async fn watch(client: Client, room_id: u64, id: LiveId, outbox: Outbox) {
    let send = |message| outbox.send(Message::Live(id, message));
    let mut attempt = 0;

    loop {
        // 每次重连都重新查询, 断开期间可能开播或下播
        let error = match client.room(room_id).await {
            Ok(room) => {
                let real_id = room.id;
                send(LiveMessage::Room(room));

                receive_events(&client, real_id, &mut attempt, &send).await
            }
            Err(error) => {
                send(LiveMessage::RoomFailed(error.to_string()));
                Some(error)
            }
        };
        if let Some(error) = error {
            tracing::warn!("直播间连接中断：{error}");
        }

        tokio::time::sleep(retry_delay(attempt)).await;
        attempt += 1;
    }
}

/// 接收弹幕直到断开, 正常关闭时返回 `None`
async fn receive_events(
    client: &Client,
    room_id: u64,
    attempt: &mut u32,
    send: &impl Fn(LiveMessage),
) -> Option<ApiError> {
    let mut connection = match client.connect(room_id).await {
        Ok(connection) => connection,
        Err(error) => return Some(error),
    };
    *attempt = 0;

    while let Some(event) = connection.next().await {
        match event {
            Ok(event) => send(LiveMessage::Event(event)),
            Err(error) => return Some(error),
        }
    }

    None
}

/// 等待 `delay` 后获取一次播放地址
pub(super) async fn fetch_streams(
    client: Client,
    room_id: u64,
    quality: Quality,
    delay: Duration,
    id: LiveId,
    outbox: Outbox,
) {
    tokio::time::sleep(delay).await;

    let result = client.streams(room_id, Some(quality)).await;
    outbox.send(Message::Live(id, LiveMessage::Streams(result)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delay_doubles_until_the_limit() {
        let delays: Vec<_> = (0..7)
            .map(|attempt| retry_delay(attempt).as_secs())
            .collect();
        assert_eq!(delays, [2, 4, 8, 16, 32, 60, 60]);
    }

    #[test]
    fn retry_delay_does_not_overflow() {
        assert_eq!(retry_delay(u32::MAX), LONGEST_RETRY);
    }
}
