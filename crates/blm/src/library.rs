//! 手动添加过的直播间，供搜索使用。

use blm_api::Room;
use blm_search::{Document, Index};

/// 按添加的先后保存直播间，并建立搜索索引。
#[derive(Default)]
pub(crate) struct Library {
    rooms: Vec<Room>,

    /// 键是直播间在 `rooms` 里的位置。
    index: Index<usize>,
}

impl Library {
    /// 添加直播间，已经有的更新信息。
    pub(crate) fn insert(&mut self, room: Room) {
        match self.rooms.iter_mut().find(|known| known.id == room.id) {
            Some(known) if *known == room => return,
            Some(known) => *known = room,
            None => self.rooms.push(room),
        }

        self.index.clear();
        for (position, room) in self.rooms.iter().enumerate() {
            self.index.insert(position, document(room));
        }
    }

    /// 查找直播间，空的查询返回全部。
    pub(crate) fn search(&self, query: &str) -> impl Iterator<Item = &Room> {
        self.index
            .search(query)
            .into_iter()
            .filter_map(|position| self.rooms.get(*position))
    }

    /// 按房间号或短号查找。
    pub(crate) fn find(&self, id: u64) -> Option<&Room> {
        self.rooms
            .iter()
            .find(|room| room.id == id || room.short_id == Some(id))
    }
}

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
}
