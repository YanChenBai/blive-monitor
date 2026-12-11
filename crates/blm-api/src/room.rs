use std::collections::HashMap;

use futures_util::future::try_join_all;
use serde::{Deserialize, Deserializer, Serialize};

use crate::client::{Client, LIVE_API};
use crate::error::ApiError;
use crate::response::{image_url, map_or_empty_list};

/// 一次最多查询多少个主播, 太多时地址会超长
const STATUS_BATCH: usize = 50;

/// 关注列表每页的数量, 和网页一致
const FOLLOWED_PAGE_SIZE: &str = "29";

/// 一个直播间和它的主播
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Room {
    /// 真实房间号, 其他接口都用它
    pub id: u64,

    /// 短号, 大部分直播间没有
    pub short_id: Option<u64>,

    /// 主播的用户 ID
    pub user_id: u64,

    /// 主播的昵称
    pub name: String,

    /// 主播头像的地址
    pub avatar_url: String,

    /// 直播标题
    pub title: String,

    /// 封面的地址, 没有封面时为空
    pub cover_url: String,

    /// 是否正在直播, 轮播录像不算
    pub is_live: bool,
}

/// 直播间接口的响应, 不包含主播的名字和头像
#[derive(Deserialize)]
pub(crate) struct RoomDetails {
    /// 主播的用户 ID
    uid: u64,

    /// 真实房间号
    room_id: u64,

    /// 短号, 没有时接口返回 0
    #[serde(deserialize_with = "short_id")]
    short_id: Option<u64>,

    /// 是否正在直播
    #[serde(deserialize_with = "is_live")]
    live_status: bool,

    /// 直播标题
    title: String,

    /// 主播设置的封面
    #[serde(default, deserialize_with = "image_url")]
    user_cover: String,

    /// 直播画面的截图, 没有封面时代替它
    #[serde(default, deserialize_with = "image_url")]
    keyframe: String,
}

impl RoomDetails {
    /// 补上主播信息, 得到完整的直播间
    pub(crate) fn with_anchor(self, anchor: Anchor) -> Room {
        Room {
            id: self.room_id,
            short_id: self.short_id,
            user_id: self.uid,
            name: anchor.info.uname,
            avatar_url: anchor.info.face,
            title: self.title,
            cover_url: first_non_empty(self.user_cover, self.keyframe),
            is_live: self.live_status,
        }
    }
}

/// 主播接口的响应
#[derive(Deserialize)]
pub(crate) struct Anchor {
    /// 主播的资料
    info: AnchorInfo,
}

/// 主播的名字和头像
#[derive(Deserialize)]
struct AnchorInfo {
    /// 昵称
    uname: String,

    /// 头像地址
    #[serde(deserialize_with = "image_url")]
    face: String,
}

/// 以主播的用户 ID 为键
///
/// 没有直播间的用户不在里面
#[derive(Deserialize)]
pub(crate) struct Statuses(#[serde(deserialize_with = "map_or_empty_list")] HashMap<u64, Status>);

/// 批量查询接口返回的一个直播间
#[derive(Deserialize)]
struct Status {
    /// 主播的用户 ID
    uid: u64,

    /// 真实房间号
    room_id: u64,

    /// 短号, 没有时接口返回 0
    #[serde(deserialize_with = "short_id")]
    short_id: Option<u64>,

    /// 是否正在直播
    #[serde(deserialize_with = "is_live")]
    live_status: bool,

    /// 直播标题
    title: String,

    /// 主播的昵称
    uname: String,

    /// 主播头像的地址
    #[serde(deserialize_with = "image_url")]
    face: String,

    /// 主播设置的封面
    #[serde(default, deserialize_with = "image_url")]
    cover_from_user: String,

    /// 直播画面的截图, 没有封面时代替它
    #[serde(default, deserialize_with = "image_url")]
    keyframe: String,
}

impl Statuses {
    /// 按请求的顺序返回, 跳过没有直播间的用户
    pub(crate) fn ordered(mut self, user_ids: &[u64]) -> Vec<Room> {
        user_ids
            .iter()
            .filter_map(|id| self.0.remove(id))
            .map(Room::from)
            .collect()
    }
}

impl From<Status> for Room {
    fn from(status: Status) -> Self {
        Self {
            id: status.room_id,
            short_id: status.short_id,
            user_id: status.uid,
            name: status.uname,
            avatar_url: status.face,
            title: status.title,
            cover_url: first_non_empty(status.cover_from_user, status.keyframe),
            is_live: status.live_status,
        }
    }
}

/// 一页关注的主播, 正在直播的排在前面
#[derive(Deserialize)]
pub(crate) struct FollowedPage {
    /// 这一页的主播, 正在直播的排在前面
    #[serde(default)]
    list: Vec<Followed>,

    /// 总页数
    #[serde(rename = "totalPage", default)]
    total_pages: u32,
}

/// 关注列表里的一个主播
#[derive(Deserialize)]
struct Followed {
    /// 主播的用户 ID
    uid: u64,

    /// 真实房间号
    roomid: u64,

    /// 主播的昵称
    uname: String,

    /// 直播标题
    title: String,

    /// 主播头像的地址
    #[serde(deserialize_with = "image_url")]
    face: String,

    /// 直播间封面
    #[serde(default, deserialize_with = "image_url")]
    room_cover: String,

    /// 是否正在直播
    #[serde(deserialize_with = "is_live")]
    live_status: bool,
}

impl FollowedPage {
    /// 取出正在直播的, 并判断后面还有没有
    ///
    /// `page` 从 1 开始
    pub(crate) fn into_live_rooms(self, page: u32) -> (Vec<Room>, bool) {
        // 正在直播的排在前面, 出现没开播的就不用再翻页
        let is_all_live = !self.list.is_empty() && self.list.iter().all(|item| item.live_status);
        let rooms = self
            .list
            .into_iter()
            .filter(|item| item.live_status)
            .map(Room::from)
            .collect();

        (rooms, is_all_live && page < self.total_pages)
    }
}

impl From<Followed> for Room {
    fn from(followed: Followed) -> Self {
        Self {
            id: followed.roomid,
            short_id: None,
            user_id: followed.uid,
            name: followed.uname,
            avatar_url: followed.face,
            title: followed.title,
            cover_url: followed.room_cover,
            is_live: followed.live_status,
        }
    }
}

impl Client {
    /// 查询直播间, `id` 可以是短号
    ///
    /// # Errors
    ///
    /// 直播间不存在时返回 [`ApiError::Rejected`], 其余见 [`ApiError`]
    pub async fn room(&self, id: u64) -> Result<Room, ApiError> {
        let url = format!("{LIVE_API}/room/v1/Room/get_info");
        let details: RoomDetails = self.get(&url, &[("id", &id.to_string())]).await?;

        let url = format!("{LIVE_API}/live_user/v1/UserInfo/get_anchor_in_room");
        let room_id = details.room_id.to_string();
        let anchor = self.get(&url, &[("roomid", &room_id)]).await?;

        Ok(details.with_anchor(anchor))
    }

    /// 批量查询主播的直播间, 按传入的顺序返回, 没有直播间的用户会跳过
    ///
    /// # Errors
    ///
    /// 任何一批失败都会返回错误, 见 [`ApiError`]
    pub async fn live_statuses(&self, user_ids: &[u64]) -> Result<Vec<Room>, ApiError> {
        let url = format!("{LIVE_API}/room/v1/Room/get_status_info_by_uids");
        let batches = user_ids.chunks(STATUS_BATCH).map(|batch| {
            let url = &url;
            async move {
                let ids: Vec<_> = batch.iter().map(u64::to_string).collect();
                let query: Vec<_> = ids.iter().map(|id| ("uids[]", id.as_str())).collect();
                let statuses: Statuses = self.get(url, &query).await?;

                Ok::<_, ApiError>(statuses.ordered(batch))
            }
        });

        let mut rooms = Vec::with_capacity(user_ids.len());
        for batch in try_join_all(batches).await? {
            rooms.extend(batch);
        }

        Ok(rooms)
    }

    /// 查询当前账号关注的, 正在直播的主播
    ///
    /// # Errors
    ///
    /// 没有登录时返回 [`ApiError::NotLoggedIn`], 其余见 [`ApiError`]
    pub async fn followed_live_rooms(&self) -> Result<Vec<Room>, ApiError> {
        self.credential()?;

        let url = format!("{LIVE_API}/xlive/web-ucenter/user/following");
        let mut rooms = Vec::new();

        for page in 1.. {
            let page_text = page.to_string();
            let query = [
                ("page", page_text.as_str()),
                ("page_size", FOLLOWED_PAGE_SIZE),
                ("ignoreRecord", "1"),
                ("hit_ab", "true"),
            ];
            let response: FollowedPage = self.get(&url, &query).await?;

            let (live, has_more) = response.into_live_rooms(page);
            rooms.extend(live);
            if !has_more {
                break;
            }
        }

        Ok(rooms)
    }
}

/// 没有短号时接口返回 0
fn short_id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    Ok(Some(u64::deserialize(deserializer)?).filter(|&id| id != 0))
}

/// 0 未开播, 1 直播中, 2 轮播录像
fn is_live<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(u8::deserialize(deserializer)? == 1)
}

/// 第一个为空时使用第二个
fn first_non_empty(first: String, second: String) -> String {
    if first.is_empty() { second } else { first }
}
