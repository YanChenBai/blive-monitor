use blm_api::{LiveEvent, Room};
use blm_search::{Document, Index};

use crate::live::LiveSettings;
use crate::saved::SavedRoom;

/// 按添加的先后保存直播间, 并建立搜索索引
#[derive(Default)]
pub(crate) struct Library {
    /// 按添加的先后排列的直播间
    rooms: Vec<SavedRoom>,

    /// 键是直播间在 `rooms` 里的位置
    index: Index<usize>,
}

impl Library {
    /// 用保存的直播间创建
    pub(crate) fn new(rooms: Vec<SavedRoom>) -> Self {
        // 保存的开播状态已经过时, 等查询后再更新
        let rooms = rooms
            .into_iter()
            .map(|saved| SavedRoom {
                room: Room {
                    is_live: false,
                    ..saved.room
                },
                settings: saved.settings.normalized(),
            })
            .collect();
        let mut library = Self {
            rooms,
            index: Index::new(),
        };
        library.rebuild_index();

        library
    }

    /// 添加直播间, 已经有的更新信息
    pub(crate) fn insert(&mut self, room: Room) {
        if self.position(room.id).is_some() {
            self.update([room]);
            return;
        }

        self.rooms.push(SavedRoom {
            room,
            settings: LiveSettings::default(),
        });
        self.rebuild_index();
    }

    /// 更新已有直播间的信息, 忽略没有添加过的
    pub(crate) fn update(&mut self, rooms: impl IntoIterator<Item = Room>) {
        let mut index_dirty = false;

        for room in rooms {
            if let Some(saved) = self
                .position(room.id)
                .and_then(|position| self.rooms.get_mut(position))
            {
                // 批量查询的接口不一定返回短号
                let short_id = room.short_id.or(saved.room.short_id);
                let updated = Room { short_id, ..room };
                if search_fields_changed(&saved.room, &updated) {
                    index_dirty = true;
                }
                saved.room = updated;
            }
        }

        if index_dirty {
            self.rebuild_index();
        }
    }

    /// 按直播连接收到的开播, 下播和改标题更新直播间, 其他事件和没有添加过的直播间忽略
    pub(crate) fn apply_event(&mut self, id: u64, event: &LiveEvent) {
        let Some(saved) = self
            .position(id)
            .and_then(|position| self.rooms.get_mut(position))
        else {
            return;
        };

        let changed = match event {
            LiveEvent::LiveStarted if !saved.room.is_live => {
                saved.room.is_live = true;
                true
            }
            LiveEvent::LiveEnded if saved.room.is_live => {
                saved.room.is_live = false;
                true
            }
            LiveEvent::RoomChanged { title } if saved.room.title != *title => {
                saved.room.title.clone_from(title);
                true
            }
            _ => false,
        };
        if changed {
            self.rebuild_index();
        }
    }

    /// 去掉直播间和它的设置, 没有添加过时什么也不做
    pub(crate) fn remove(&mut self, id: u64) {
        let Some(position) = self.position(id) else {
            return;
        };

        self.rooms.remove(position);
        self.rebuild_index();
    }

    /// 查找直播间, 空的查询返回全部
    pub(crate) fn search(&self, query: &str) -> impl Iterator<Item = &Room> {
        self.index
            .search(query)
            .into_iter()
            .filter_map(|position| self.rooms.get(*position))
            .map(|saved| &saved.room)
    }

    /// 按房间号或短号查找
    pub(crate) fn find(&self, id: u64) -> Option<&Room> {
        let saved = self.rooms.get(self.position(id)?)?;

        Some(&saved.room)
    }

    /// 这个直播间上次使用的设置, 没有添加过时是默认值
    pub(crate) fn settings(&self, id: u64) -> LiveSettings {
        self.position(id)
            .and_then(|position| self.rooms.get(position))
            .map_or_else(LiveSettings::default, |saved| saved.settings)
    }

    /// 记住设置, 没有添加过的直播间忽略
    pub(crate) fn remember(&mut self, id: u64, settings: LiveSettings) {
        if let Some(saved) = self
            .position(id)
            .and_then(|position| self.rooms.get_mut(position))
        {
            saved.settings = settings;
        }
    }

    /// 所有直播间, 按添加的先后排列
    pub(crate) fn rooms(&self) -> &[SavedRoom] {
        &self.rooms
    }

    /// 按房间号或短号查找在 `rooms` 里的位置
    fn position(&self, id: u64) -> Option<usize> {
        self.rooms
            .iter()
            .position(|saved| saved.room.id == id || saved.room.short_id == Some(id))
    }

    /// 按当前的直播间重新建立索引
    fn rebuild_index(&mut self) {
        self.index.clear();
        for (position, saved) in self.rooms.iter().enumerate() {
            self.index.insert(position, document(&saved.room));
        }
    }
}

/// 直播间影响搜索索引的字段是否发生变化
fn search_fields_changed(old: &Room, new: &Room) -> bool {
    old.id != new.id
        || old.short_id != new.short_id
        || old.name != new.name
        || old.title != new.title
        || old.is_live != new.is_live
}

/// 直播间可以被搜索的内容
fn document(room: &Room) -> Document {
    let identifiers = [Some(room.id), room.short_id];

    Document {
        texts: vec![room.name.clone(), room.title.clone()],
        identifiers: identifiers
            .into_iter()
            .flatten()
            .map(|id| id.to_string())
            .collect(),
        is_live: room.is_live,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn room(id: u64, name: &str) -> Room {
        Room {
            id,
            short_id: None,
            user_id: 1,
            name: name.to_owned(),
            avatar_url: String::new(),
            title: String::new(),
            cover_url: String::new(),
            is_live: true,
        }
    }

    fn quiet() -> LiveSettings {
        LiveSettings {
            volume: 10,
            ..LiveSettings::default()
        }
    }

    #[test]
    fn changed_title_can_be_searched() {
        let mut library = Library::new(Vec::new());
        library.insert(room(1, "主播"));
        let event = LiveEvent::RoomChanged {
            title: "新标题".to_owned(),
        };
        library.apply_event(1, &event);
        assert_eq!(library.search("新标题").count(), 1);
    }

    #[test]
    fn live_ended_marks_the_room_offline() {
        let mut library = Library::new(Vec::new());
        library.insert(room(1, "主播"));
        library.apply_event(1, &LiveEvent::LiveEnded);
        assert!(!library.rooms()[0].room.is_live);
    }

    #[test]
    fn inserting_a_known_room_updates_it() {
        let mut library = Library::default();
        library.insert(room(1, "旧名字"));
        library.insert(room(1, "新名字"));
        let names: Vec<_> = library.search("").map(|room| room.name.as_str()).collect();
        assert_eq!(names, ["新名字"]);
    }

    #[test]
    fn room_is_found_by_short_number() {
        let mut library = Library::default();
        library.insert(Room {
            short_id: Some(6),
            ..room(7_734_200, "赛事")
        });
        assert_eq!(library.find(6).map(|room| room.id), Some(7_734_200));
    }

    #[test]
    fn updating_a_room_keeps_its_settings() {
        let mut library = Library::default();
        library.insert(room(1, "甲"));
        library.remember(1, quiet());
        library.insert(room(1, "乙"));
        assert_eq!(library.settings(1), quiet());
    }

    #[test]
    fn removed_room_is_no_longer_found() {
        let mut library = Library::default();
        library.insert(room(1, "甲"));
        library.remove(1);
        assert!(library.find(1).is_none());
    }

    #[test]
    fn removed_room_is_no_longer_searchable() {
        let mut library = Library::default();
        library.insert(room(1, "甲"));
        library.insert(room(2, "乙"));
        library.remove(1);
        let names: Vec<_> = library.search("").map(|room| room.name.as_str()).collect();
        assert_eq!(names, ["乙"]);
    }

    #[test]
    fn update_ignores_unknown_rooms() {
        let mut library = Library::default();
        library.update([room(1, "甲")]);
        assert_eq!(library.rooms(), []);
    }

    #[test]
    fn saved_rooms_start_offline() {
        let library = Library::new(vec![SavedRoom {
            room: room(1, "甲"),
            settings: quiet(),
        }]);
        assert_eq!(library.find(1).map(|room| room.is_live), Some(false));
    }
}
