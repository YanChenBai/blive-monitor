use std::collections::HashSet;

use serde_json::json;

use super::{Axis, Layout, LayoutError, MAX_PANES, Pane, PaneId, Preset, Side};

/// 四个方向, 供随机操作选择
const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Up, Side::Down];

/// 每种预设和它应有的窗格数
const PRESETS: [(Preset, usize); 8] = [
    (Preset::One, 1),
    (Preset::Four, 4),
    (Preset::Six, 6),
    (Preset::Nine, 9),
    (Preset::Twelve, 12),
    (Preset::OneLargeFive, 6),
    (Preset::OneLargeSeven, 8),
    (Preset::TwoLargeFour, 6),
];

/// 比较 `f32` 坐标时允许的误差
const TOLERANCE: f32 = 0.000_01;

#[test]
fn presets_cover_the_grid_without_overlap() {
    for (preset, count) in PRESETS {
        let layout = Layout::preset(preset);
        assert_eq!(layout.panes().len(), count);
        assert_tiled(&layout);
    }
}

#[test]
fn split_fails_when_layout_is_full() {
    let mut layout = Layout::preset(Preset::Twelve);
    let before = layout.clone();
    let pane = layout.panes()[0].id();

    assert_eq!(layout.split(pane, Side::Right), Err(LayoutError::Full));
    assert_eq!(layout, before);
}

#[test]
fn split_places_the_new_pane_on_the_requested_side() {
    for side in SIDES {
        let mut layout = Layout::preset(Preset::One);
        let original = layout.panes()[0].id();
        let created = layout.split(original, side).unwrap();
        let kept = layout.rect(original).unwrap();
        let new = layout.rect(created).unwrap();

        assert_ne!(created, original);
        assert_eq!(layout.panes()[0].id(), original);
        match side {
            Side::Left => assert_close(new.x + new.width, kept.x),
            Side::Right => assert_close(kept.x + kept.width, new.x),
            Side::Up => assert_close(new.y + new.height, kept.y),
            Side::Down => assert_close(kept.y + kept.height, new.y),
        }
        assert_close(new.width * new.height, 0.5);
        assert_tiled(&layout);
    }
}

/// 中点附近已有分隔线时共用它, 不产生很窄的轨道
#[test]
fn split_snaps_to_a_divider_near_the_midpoint() {
    let mut layout = Layout::preset(Preset::OneLargeFive);
    let pane = layout.panes()[0].id();
    layout.move_divider(Axis::Horizontal, 0, 0.01).unwrap();
    let created = layout.split(pane, Side::Right).unwrap();

    assert_eq!(layout.panes().last().unwrap().area().column, 1);
    assert_close(layout.rect(created).unwrap().x, 1.0 / 3.0 + 0.01);
    assert_tiled(&layout);
}

#[test]
fn grow_is_blocked_by_occupied_neighbors() {
    let mut layout = Layout::preset(Preset::Four);
    let before = layout.clone();
    let pane = layout.panes()[0].id();

    assert!(!layout.can_grow(pane, Side::Right, |_| false));
    assert_eq!(
        layout.grow(pane, Side::Right, |_| false),
        Err(LayoutError::Blocked)
    );
    assert_eq!(layout, before);
}

/// 邻格深度不同时, 只占用最浅的那一段
#[test]
fn grow_claims_the_shallowest_strip_from_aligned_neighbors() {
    let mut layout = Layout::preset(Preset::OneLargeFive);
    let pane = layout.panes()[0].id();
    let deeper = layout.panes()[1].id();
    let shallow = layout.panes()[2].id();
    let extra = layout.split(shallow, Side::Right).unwrap();

    assert!(layout.can_grow(pane, Side::Right, |_| true));
    assert_eq!(layout.grow(pane, Side::Right, |_| true).unwrap(), [shallow]);
    assert!(layout.rect(deeper).is_some());
    assert!(layout.rect(extra).is_some());
    assert_close(layout.rect(pane).unwrap().width, 5.0 / 6.0);
    assert_tiled(&layout);
}

/// 邻格比自己长时不能只占一部分, 否则它不再是矩形
#[test]
fn grow_cannot_take_part_of_an_occupied_pane() {
    let mut layout = Layout::preset(Preset::OneLargeFive);
    let pane = layout.panes()[0].id();
    let deeper = layout.panes()[1].id();
    let shallow = layout.panes()[2].id();
    layout.split(shallow, Side::Right).unwrap();
    let before = layout.clone();

    assert_eq!(
        layout.grow(pane, Side::Right, |id| id != deeper),
        Err(LayoutError::Blocked)
    );
    assert_eq!(layout, before);
}

#[test]
fn remove_rejects_the_last_pane() {
    let mut layout = Layout::preset(Preset::One);
    let before = layout.clone();
    let pane = layout.panes()[0].id();

    assert!(!layout.can_remove(pane));
    assert_eq!(layout.remove(pane), Err(LayoutError::LastPane));
    assert_eq!(layout, before);
}

#[test]
fn remove_fills_from_the_left_when_neighbors_tie() {
    let mut layout = Layout::preset(Preset::Four);
    let pane = layout.panes()[3].id();
    let left = layout.panes()[2].id();

    assert!(layout.can_remove(pane));
    layout.remove(pane).unwrap();

    assert!(layout.rect(pane).is_none());
    assert_close(layout.rect(left).unwrap().width, 1.0);
    assert_tiled(&layout);
}

#[test]
fn move_divider_clamps_the_second_track_to_ten_percent() {
    let mut layout = Layout::preset(Preset::Four);
    let right = layout.panes()[1].id();

    layout.move_divider(Axis::Horizontal, 0, f32::MAX).unwrap();
    assert_close(layout.rect(right).unwrap().width, 0.1);
    assert_tiled(&layout);
}

/// 已经比下限更窄的轨道可以保持原样, 不会被强行撑大
#[test]
fn move_divider_preserves_tracks_already_below_the_minimum() {
    let mut layout = Layout::preset(Preset::One);
    let pane = layout.panes()[0].id();
    for _ in 0..4 {
        layout.split(pane, Side::Right).unwrap();
    }
    let before = layout.clone();

    layout.move_divider(Axis::Horizontal, 0, 1.0).unwrap();
    assert_eq!(layout, before);
}

#[test]
fn move_divider_rejects_nonfinite_deltas() {
    let mut layout = Layout::preset(Preset::Four);
    let before = layout.clone();

    for delta in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            layout.move_divider(Axis::Vertical, 0, delta),
            Err(LayoutError::Invalid)
        );
        assert_eq!(layout, before);
    }
}

#[test]
fn move_divider_rejects_outside_indices() {
    let mut layout = Layout::preset(Preset::Four);

    for index in [1, usize::MAX] {
        assert_eq!(
            layout.move_divider(Axis::Vertical, index, 0.5),
            Err(LayoutError::UnknownDivider)
        );
    }
}

/// 大小按实际像素比较, 一样大时选第一个
#[test]
fn largest_uses_pixel_aspect_and_prefers_the_first_pane_on_ties() {
    let layout = Layout::preset(Preset::Four);
    let first = layout.panes()[0].id();

    assert_eq!(layout.largest(800.0, 400.0), Some((first, Side::Right)));
    assert_eq!(layout.largest(400.0, 800.0), Some((first, Side::Down)));
    assert_eq!(layout.largest(f32::NAN, 800.0), None);
}

#[test]
fn serialization_round_trip_preserves_resized_layout_and_pane_ids() {
    let mut layout = Layout::preset(Preset::OneLargeSeven);
    layout.move_divider(Axis::Vertical, 0, 0.05).unwrap();
    let pane = layout.panes()[0].id();
    layout.split(pane, Side::Down).unwrap();

    let json = serde_json::to_string(&layout).unwrap();
    let restored = serde_json::from_str::<Layout>(&json).unwrap();
    assert_eq!(layout, restored);
}

/// 反复调整产生的小数在保存后一位不变
#[test]
fn serialization_round_trip_preserves_accumulated_track_weights() {
    let mut layout = Layout::preset(Preset::Four);

    for step in 1..50 {
        let delta = (step as f32).sin() * 0.03;
        layout.move_divider(Axis::Vertical, 0, delta).unwrap();
        let json = serde_json::to_string(&layout).unwrap();
        let restored = serde_json::from_str::<Layout>(&json).unwrap();

        assert_eq!(layout, restored);
    }
}

#[test]
fn deserialization_rejects_malformed_layouts() {
    let layout = Layout::preset(Preset::Four);
    let valid = serde_json::to_value(layout).unwrap();
    let mut repeated_panes = valid["panes"].clone();
    let panes = repeated_panes.as_array_mut().unwrap();
    panes.resize(MAX_PANES + 1, panes[0].clone());

    let cases = [
        ("/panes/0/area/column_span", json!(2)),
        ("/panes/0/area/column_span", json!(0)),
        ("/panes/1/area/column", json!(2)),
        ("/panes/1/area/column", json!(u16::MAX)),
        ("/panes/1/id", valid["panes"][0]["id"].clone()),
        ("/columns/0", json!(0.0)),
        ("/rows/0", json!(-1.0)),
        ("/panes", repeated_panes),
        ("/panes", json!([])),
    ];

    for (path, value) in cases {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(path).unwrap() = value;
        assert!(serde_json::from_value::<Layout>(invalid).is_err(), "{path}");
    }

    let mut gap = valid;
    gap["panes"].as_array_mut().unwrap().pop();
    assert!(serde_json::from_value::<Layout>(gap).is_err());
}

/// 用固定种子随机执行各种操作, 每一步都检查铺满和标识
#[test]
fn random_operations_preserve_tiling_and_surviving_ids() {
    let mut seed = 0x4c41_594fu32;

    for (preset, _) in PRESETS {
        let mut layout = Layout::preset(preset);
        let mut issued = pane_ids(&layout);

        for _ in 0..1_000 {
            let before = layout.clone();
            let mut expected = pane_ids(&layout);
            let pane = layout.panes()[(random(&mut seed) as usize) % expected.len()].id();
            let side = SIDES[(random(&mut seed) % 4) as usize];
            let result = match random(&mut seed) % 5 {
                0 | 1 => layout.split(pane, side).map(|created| {
                    assert!(issued.insert(created));
                    expected.insert(created);
                }),
                2 => layout.grow(pane, side, |_| true).map(|removed| {
                    for id in removed {
                        assert!(expected.remove(&id));
                    }
                }),
                3 => layout.remove(pane).map(|()| {
                    assert!(expected.remove(&pane));
                }),
                _ => {
                    let axis = if random(&mut seed).is_multiple_of(2) {
                        Axis::Horizontal
                    } else {
                        Axis::Vertical
                    };
                    let index = (random(&mut seed) % 5) as usize;
                    let delta = (random(&mut seed) % 201) as f32 / 100.0 - 1.0;
                    layout.move_divider(axis, index, delta)
                }
            };

            if result.is_err() {
                assert_eq!(layout, before);
            }

            assert_eq!(pane_ids(&layout), expected);
            assert_tiled(&layout);
        }
    }
}

/// xorshift 伪随机数, 让失败可以重现
fn random(seed: &mut u32) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed
}

/// 布局里所有窗格的标识
fn pane_ids(layout: &Layout) -> HashSet<PaneId> {
    layout.panes().iter().map(Pane::id).collect()
}

/// 检查窗格不越界, 不重叠, 并且正好铺满
fn assert_tiled(layout: &Layout) {
    assert!((1..=MAX_PANES).contains(&layout.panes().len()));
    assert_eq!(pane_ids(layout).len(), layout.panes().len());

    let rects: Vec<_> = layout
        .panes()
        .iter()
        .map(|pane| layout.rect(pane.id()).unwrap())
        .collect();
    let mut covered = 0.0;

    for (index, rect) in rects.iter().enumerate() {
        let right = rect.x + rect.width;
        let bottom = rect.y + rect.height;
        assert!(rect.x >= 0.0 && right <= 1.0 + TOLERANCE);
        assert!(rect.y >= 0.0 && bottom <= 1.0 + TOLERANCE);
        assert!(rect.width > 0.0 && rect.height > 0.0);
        covered += rect.width * rect.height;

        for other in &rects[..index] {
            let overlap_x = right.min(other.x + other.width) - rect.x.max(other.x);
            let overlap_y = bottom.min(other.y + other.height) - rect.y.max(other.y);
            assert!(overlap_x <= TOLERANCE || overlap_y <= TOLERANCE);
        }
    }

    assert_close(covered, 1.0);
}

/// 在误差范围内相等
fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() <= TOLERANCE,
        "{actual} != {expected}"
    );
}
