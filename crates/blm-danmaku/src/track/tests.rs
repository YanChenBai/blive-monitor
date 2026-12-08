//! 验证轨道排布、运动和视口变化的边界。

use std::time::Duration;

use super::{Track, TrackOptions};

fn options() -> TrackOptions {
    TrackOptions {
        width: 320.0,
        height: 200.0,
        rows: 1,
        font_size: 20.0,
        duration: Duration::from_secs(6),
    }
}

#[test]
fn push_rejects_faster_item_that_would_catch_previous_item() {
    let mut track = Track::new(options());
    assert!(track.push(Duration::ZERO, 80.0, "前").is_some());

    assert!(
        track
            .push(Duration::from_millis(1500), 280.0, "后")
            .is_none()
    );
}

#[test]
fn visible_keeps_two_items_apart_until_the_first_leaves() {
    let mut track = Track::new(options());
    assert!(track.push(Duration::ZERO, 80.0, "前").is_some());
    assert!(track.push(Duration::from_secs(3), 280.0, "后").is_some());

    for elapsed_ms in (3000..6000).step_by(25) {
        let mut visible = track.visible(Duration::from_millis(elapsed_ms));
        let first = visible
            .next()
            .map(|entry| (entry.item, entry.left, entry.top));
        let second = visible
            .next()
            .map(|entry| (entry.item, entry.left, entry.top));

        assert!(
            matches!((first, second), (Some((&"前", first_left, first_top)), Some((&"后", second_left, second_top)))
            if first_top == second_top && first_left + 80.0 <= second_left)
        );
    }
}

#[test]
fn push_reuses_occupied_row_after_the_entry_moves_far_enough() {
    let mut track = Track::new(options());
    assert!(track.push(Duration::ZERO, 80.0, ()).is_some());
    assert!(track.push(Duration::from_secs(1), 80.0, ()).is_none());

    let placement = track.push(Duration::from_secs(2), 80.0, ());

    assert!(matches!(placement, Some(placement) if placement.row == 0 && placement.top == 10.0));
}

#[test]
fn push_uses_only_two_rows_when_height_fits_two() {
    let mut track = Track::new(TrackOptions {
        height: 76.0,
        rows: 10,
        ..options()
    });

    let first = track.push(Duration::ZERO, 80.0, ());
    let second = track.push(Duration::ZERO, 80.0, ());

    assert_eq!(first.map(|placement| placement.row), Some(0));
    assert_eq!(second.map(|placement| placement.row), Some(1));
    assert!(track.push(Duration::ZERO, 80.0, ()).is_none());
}

#[test]
fn push_rejects_item_when_height_fits_no_rows() {
    let mut track = Track::new(TrackOptions {
        height: 42.0,
        ..options()
    });

    assert!(track.push(Duration::ZERO, 80.0, ()).is_none());
}

#[test]
fn resize_preserves_motion_and_removes_rows_that_no_longer_fit() {
    let mut track = Track::new(TrackOptions {
        rows: 2,
        ..options()
    });
    assert!(track.push(Duration::ZERO, 80.0, "保留").is_some());
    assert!(track.push(Duration::ZERO, 80.0, "移除").is_some());
    let now = Duration::from_secs(3);
    let before = track.visible(now).next().map(|entry| entry.left);

    track.resize(TrackOptions {
        width: 200.0,
        height: 43.0,
        rows: 2,
        ..options()
    });
    let remaining: Vec<_> = track
        .visible(now)
        .map(|entry| (*entry.item, Some(entry.left), entry.top))
        .collect();

    assert_eq!(remaining, [("保留", before, 10.0)]);
}

#[test]
fn resize_to_zero_width_hides_entries_until_width_returns() {
    let mut track = Track::new(options());
    assert!(track.push(Duration::ZERO, 80.0, ()).is_some());
    let now = Duration::from_secs(1);

    track.resize(TrackOptions {
        width: 0.0,
        ..options()
    });
    assert_eq!(track.visible(now).count(), 0);
    assert!(track.push(now, 80.0, ()).is_none());

    track.resize(options());
    assert_eq!(track.visible(now).count(), 1);
}

#[test]
fn visible_keeps_finite_position_when_time_goes_backwards() {
    let mut track = Track::new(options());
    assert!(track.push(Duration::from_secs(4), 80.0, ()).is_some());
    let before = track
        .visible(Duration::from_secs(5))
        .next()
        .map(|entry| entry.left);

    let after = track.visible(Duration::ZERO).next().map(|entry| entry.left);

    assert!(
        matches!((before, after), (Some(before), Some(after)) if after.is_finite() && before == after)
    );
}

#[test]
fn visible_clears_item_at_the_end_of_its_duration() {
    let options = options();
    let duration = options.duration;
    let mut track = Track::new(options);
    assert!(track.push(Duration::ZERO, 80.0, ()).is_some());

    assert_eq!(track.visible(duration).count(), 0);
    assert!(track.is_empty());
}

#[test]
fn clear_removes_all_items_and_allows_reusing_the_track() {
    let mut track = Track::new(options());
    assert!(track.push(Duration::from_secs(8), 80.0, ()).is_some());

    track.clear();

    assert!(track.is_empty());
    assert!(track.push(Duration::ZERO, 80.0, ()).is_some());
    assert_eq!(track.visible(Duration::from_secs(6)).count(), 0);
}
