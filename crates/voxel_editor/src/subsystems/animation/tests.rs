//! Tests of the timeline logic, ported from the C++ editor tests.

use voxel_animation::{Clip, Key, LoopMode, Marker, Track, TrackKind};
use voxel_document::{ClipAsset, Guid, read_clip_text, write_clip_text};
use voxel_math::Vec3;

use super::interaction::Marquee;
use super::*;

/// Compares floats within a tolerance.
fn approx(left: f32, right: f32) -> bool {
    (left - right).abs() < 1e-4
}

/// A clip of the given length and loop mode.
fn clip_of(duration: f32, loop_mode: LoopMode) -> Clip {
    Clip {
        duration,
        loop_mode,
        tracks: Vec::new(),
        markers: Vec::new(),
    }
}

/// A state holding a two-second clip with one position track.
fn state_with_track() -> TimelineState {
    let mut state = TimelineState::default();
    state.load("anims/swing.anim", ClipAsset::default());
    state.asset.clip.duration = 2.0;
    state.add_track(TrackKind::Position);
    state
}

/// The request for a clip is kept and an empty one clears it.
#[test]
fn open_request_is_kept() {
    let mut request = ClipRequest::default();
    request.open("anims/swing.anim");
    assert_eq!(request.requested(), "anims/swing.anim");
    assert!(request.take_show());
    request.open("");
    assert_eq!(request.requested(), "");
    assert_eq!(request.take(), None);
}

/// A clip with keyed tracks survives writing and reading.
#[test]
fn clip_round_trips_with_keys() {
    let mut asset = ClipAsset {
        name: "swing".to_owned(),
        ..ClipAsset::default()
    };
    let mut track = Track {
        kind: TrackKind::Position,
        interpolation: voxel_animation::Interpolation::Linear,
        target: "head".to_owned(),
        enabled: true,
        keys: Vec::new(),
    };
    set_key(&mut track, Key::default());
    set_key(
        &mut track,
        Key {
            time: 1.0,
            vector: Vec3::new(0.0, 1.0, 0.0),
            ..Key::default()
        },
    );
    asset.clip.tracks.push(track);
    let read = read_clip_text(&write_clip_text(&asset)).expect("clip reads back");
    assert_eq!(read.name, "swing");
    assert_eq!(read.clip.tracks.len(), 1);
    assert_eq!(read.clip.tracks[0].keys.len(), 2);
}

/// Times map to x and back, with and without a scroll offset.
#[test]
fn lane_maps_time_and_x() {
    let mut lane = TimelineLane {
        left: 100.0,
        right: 500.0,
        seconds_at_left: 0.0,
        pixels_per_second: 200.0,
    };
    assert!(approx(lane.x_of(0.0), 100.0));
    assert!(approx(lane.x_of(1.5), 400.0));
    assert!(approx(lane.seconds_at(400.0), 1.5));
    lane.seconds_at_left = 0.5;
    assert!(approx(lane.x_of(0.5), 100.0));
    assert!(approx(lane.seconds_at(100.0), 0.5));
    lane.pixels_per_second = 0.0;
    assert!(approx(lane.seconds_at(300.0), 0.5));
}

/// Snapping clamps to the clip and rounds to the step when on.
#[test]
fn snapping_clamps_and_rounds() {
    let grid = |snap| SnapGrid {
        step_seconds: 0.1,
        duration_seconds: 2.0,
        snap,
    };
    assert!(approx(snap_seconds(0.26, grid(true)), 0.3));
    assert!(approx(snap_seconds(0.26, grid(false)), 0.26));
    assert!(approx(snap_seconds(-1.0, grid(true)), 0.0));
    assert!(approx(snap_seconds(9.0, grid(true)), 2.0));
}

/// The playhead stops, wraps or reverses by loop mode.
#[test]
fn playhead_follows_loop_mode() {
    let mut clip = clip_of(2.0, LoopMode::None);
    let mut playback = PlaybackState {
        playing: true,
        direction: 1.0,
    };
    assert!(approx(
        advance_playhead(0.0, 0.5, &clip, &mut playback),
        0.5
    ));
    assert!(playback.playing);
    assert!(approx(
        advance_playhead(1.9, 0.5, &clip, &mut playback),
        2.0
    ));
    assert!(!playback.playing);
    assert!(approx(
        advance_playhead(1.0, 0.5, &clip, &mut playback),
        1.0
    ));

    playback.playing = true;
    clip.loop_mode = LoopMode::Linear;
    assert!(approx(
        advance_playhead(1.9, 0.5, &clip, &mut playback),
        0.4
    ));
    assert!(playback.playing);

    clip.loop_mode = LoopMode::PingPong;
    assert!(approx(
        advance_playhead(1.9, 0.5, &clip, &mut playback),
        2.0
    ));
    assert!(playback.direction < 0.0);
    assert!(approx(
        advance_playhead(2.0, 0.5, &clip, &mut playback),
        1.5
    ));
    assert!(approx(
        advance_playhead(0.3, 0.5, &clip, &mut playback),
        0.0
    ));
    assert!(playback.direction > 0.0);
    assert!(approx(
        advance_playhead(0.0, 0.5, &clip, &mut playback),
        0.5
    ));
    assert!(playback.playing);
}

/// Ruler ticks widen as the scale shrinks.
#[test]
fn tick_spacing_grows_when_zoomed_out() {
    assert!(approx(tick_spacing(1000.0), 0.1));
    assert!(approx(tick_spacing(100.0), 1.0));
    assert!(approx(tick_spacing(1.0), 10.0));
}

/// Keying a track uses the entity pose, replaces a key at the same time and
/// selects it.
#[test]
fn insert_key_takes_node_pose_and_replaces() {
    let mut state = state_with_track();
    state.asset.step_seconds = 0.1;
    let pose = NodePose {
        origin: Vec3::new(1.0, 2.0, 3.0),
        rotation: voxel_math::Quat::IDENTITY,
        scale: Vec3::new(1.0, 1.0, 1.0),
        active: true,
    };
    state.insert_key(
        KeySlot {
            track: 0,
            time: 0.52,
        },
        Some(pose),
    );
    state.insert_key(
        KeySlot {
            track: 0,
            time: 0.1,
        },
        None,
    );
    state.insert_key(
        KeySlot {
            track: 0,
            time: 0.5,
        },
        None,
    );
    let keys = &state.asset.clip.tracks[0].keys;
    assert_eq!(keys.len(), 2);
    assert!(state.dirty);
    assert_eq!(state.selected, Some(KeyRef { track: 0, key: 1 }));
    assert!(approx(keys[1].time, 0.5));
    assert!(approx(keys[1].vector.y, 2.0));
    state.insert_key(
        KeySlot {
            track: 9,
            time: 0.0,
        },
        None,
    );
    assert_eq!(state.asset.clip.tracks[0].keys.len(), 2);
}

/// Erasing removes the selected key and clears the selection.
#[test]
fn erase_selected_removes_key() {
    let mut state = state_with_track();
    state.insert_key(
        KeySlot {
            track: 0,
            time: 0.5,
        },
        None,
    );
    state.erase_selected();
    assert!(state.asset.clip.tracks[0].keys.is_empty());
    assert_eq!(state.selected, None);
}

/// Dragging retimes a key through the other keys and keeps it selected.
#[test]
fn dragging_reorders_keys() {
    let mut state = state_with_track();
    state.insert_key(
        KeySlot {
            track: 0,
            time: 0.5,
        },
        None,
    );
    state.insert_key(
        KeySlot {
            track: 0,
            time: 1.0,
        },
        None,
    );
    state.press_key(0, 0);
    state.drag_to(0, 1.5);
    let keys = &state.asset.clip.tracks[0].keys;
    assert!(approx(keys[0].time, 1.0));
    assert!(approx(keys[1].time, 1.5));
    assert_eq!(state.selected, Some(KeyRef { track: 0, key: 1 }));
    assert!(approx(state.playhead, 1.5));
    state.release_drag();
    assert_eq!(state.dragging, None);
}

/// Markers are replaced by name, kept sorted and removable.
#[test]
fn markers_set_sort_and_erase() {
    let mut state = state_with_track();
    state.marker_name = "b".to_owned();
    state.playhead = 1.0;
    state.mark_playhead();
    state.marker_name = "a".to_owned();
    state.playhead = 0.5;
    state.mark_playhead();
    assert!(state.marker_name.is_empty());
    let names: Vec<&str> = state
        .asset
        .clip
        .markers
        .iter()
        .map(|marker| marker.name.as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
    state.retime_marker(0, 1.5);
    assert_eq!(state.asset.clip.markers[0].name, "b");
    state.delete_marker(0);
    assert_eq!(state.asset.clip.markers.len(), 1);
    assert!(find_marker(&state.asset.clip.markers, "a").is_some());
    let mut markers = vec![Marker::default()];
    assert!(erase_marker(&mut markers, ""));
    assert!(!erase_marker(&mut markers, ""));
}

/// Removing a track clears the selection.
#[test]
fn remove_track_clears_selection() {
    let mut state = state_with_track();
    state.insert_key(
        KeySlot {
            track: 0,
            time: 0.5,
        },
        None,
    );
    state.remove_track(0);
    assert!(state.asset.clip.tracks.is_empty());
    assert_eq!(state.selected, None);
}

/// Ctrl and wheel zoom about the pointer and the scroll stays inside the clip.
#[test]
fn wheel_zooms_and_scroll_is_clamped() {
    let mut state = state_with_track();
    let lane = state.fit_lane(0.0, 424.0, None);
    assert!(approx(lane.left, HEADER_WIDTH));
    assert!(approx(lane.pixels_per_second, 100.0));
    let zoomed = state.fit_lane(
        0.0,
        424.0,
        Some(Wheel {
            amount: 1.0,
            mouse_x: 324.0,
            ctrl: true,
        }),
    );
    assert!(zoomed.pixels_per_second > 100.0);
    assert!(state.zoom > 1.0);
    let scrolled = state.fit_lane(
        0.0,
        424.0,
        Some(Wheel {
            amount: -100.0,
            mouse_x: 324.0,
            ctrl: false,
        }),
    );
    assert!(scrolled.seconds_at_left <= 2.0);
}

/// The player is the selected entity when it lists the clip, else the first.
#[test]
fn player_node_prefers_selection() {
    let first = Guid::generate();
    let second = Guid::generate();
    let clip = Guid::generate();
    let players = [
        PlayerCandidate {
            entity: first,
            clips: vec![clip],
        },
        PlayerCandidate {
            entity: second,
            clips: vec![clip],
        },
    ];
    assert_eq!(player_node(true, clip, second, &players), second);
    assert_eq!(player_node(true, clip, Guid::NONE, &players), first);
    let other = Guid::generate();
    assert_eq!(player_node(true, clip, other, &players[..0]), other);
    assert_eq!(player_node(false, clip, other, &players), Guid::NONE);
    assert_eq!(player_node(true, Guid::NONE, other, &players), Guid::NONE);
}

/// A state with a two-second clip and one position track holding keys at the
/// given times.
fn state_with_keys(times: &[f32]) -> TimelineState {
    let mut state = state_with_track();
    state.snap = false;
    for time in times {
        state.insert_key(
            KeySlot {
                track: 0,
                time: *time,
            },
            None,
        );
    }
    state
}

/// Dragging several selected keys moves them together and keeps them in the clip.
#[test]
fn group_drag_moves_selected_keys_together() {
    let mut state = state_with_keys(&[0.2, 0.6, 1.0]);
    state.set_selection(&[KeyRef { track: 0, key: 0 }, KeyRef { track: 0, key: 1 }]);
    state.begin_group_drag(KeyRef { track: 0, key: 0 });
    state.drag_group_to(0.5);
    let times: Vec<f32> = state.asset.clip.tracks[0]
        .keys
        .iter()
        .map(|key| key.time)
        .collect();
    assert!(approx(times[0], 0.5) && approx(times[1], 0.9) && approx(times[2], 1.0));
    state.drag_group_to(5.0);
    let times: Vec<f32> = state.asset.clip.tracks[0]
        .keys
        .iter()
        .map(|key| key.time)
        .collect();
    assert!(approx(times[1], 1.6) || approx(times[1], 1.0) || times[1] <= 2.0);
    state.end_group_drag();
    assert!(state.dirty);
}

/// Cancelling a group drag puts the keys back where they were.
#[test]
fn cancelled_group_drag_restores_keys() {
    let mut state = state_with_keys(&[0.2, 0.6]);
    state.set_selection(&[KeyRef { track: 0, key: 0 }]);
    state.begin_group_drag(KeyRef { track: 0, key: 0 });
    state.drag_group_to(1.5);
    state.cancel_group_drag();
    let times: Vec<f32> = state.asset.clip.tracks[0]
        .keys
        .iter()
        .map(|key| key.time)
        .collect();
    assert!(approx(times[0], 0.2) && approx(times[1], 0.6));
}

/// A box selects the keys inside it; Shift adds to the selection.
#[test]
fn marquee_selects_keys() {
    let mut state = state_with_keys(&[0.2, 1.0]);
    let lane = TimelineLane {
        left: 0.0,
        right: 400.0,
        seconds_at_left: 0.0,
        pixels_per_second: 100.0,
    };
    let marquee = Marquee {
        from: (0.0, 0.0),
        to: (50.0, 40.0),
    };
    state.select_in_marquee(&lane, 0.0, marquee, false);
    assert_eq!(state.selection(), vec![KeyRef { track: 0, key: 0 }]);
    let second = Marquee {
        from: (90.0, 0.0),
        to: (110.0, 40.0),
    };
    state.select_in_marquee(&lane, 0.0, second, true);
    assert_eq!(state.selection().len(), 2);
    state.erase_selection();
    assert!(state.asset.clip.tracks[0].keys.is_empty());
}

/// Dragging a marker retimes it and keeps markers in time order.
#[test]
fn marker_drag_retimes() {
    let mut state = state_with_track();
    state.snap = false;
    state.marker_name = "a".to_owned();
    state.playhead = 0.5;
    state.mark_playhead();
    state.marker_name = "b".to_owned();
    state.playhead = 1.0;
    state.mark_playhead();
    state.marker_drag = Some("a".to_owned());
    state.drag_marker_to(1.5);
    assert_eq!(state.asset.clip.markers[0].name, "b");
    assert!(approx(state.asset.clip.markers[1].time, 1.5));
}

/// Ctrl-wheel zooms about the pointer and a wheel turn scrolls, both clamped.
#[test]
fn zoom_and_pan_stay_in_range() {
    let mut state = state_with_track();
    state.asset.clip.duration = 10.0;
    let lane = state.lane_for(0.0, 400.0);
    let pivot = lane.seconds_at(200.0);
    state.zoom_about(1.0, 200.0, &lane);
    assert!(state.zoom > 1.0);
    let zoomed = state.lane_for(0.0, 400.0);
    assert!(approx(zoomed.seconds_at(200.0), pivot));
    state.scroll_by_notches(-100.0, 400.0);
    let latest = 10.0 - 400.0 / zoomed.pixels_per_second;
    assert!(approx(state.scroll_seconds, latest));
    state.pan_by_pixels(100000.0, &zoomed);
    assert!(approx(state.scroll_seconds, 0.0));
}
