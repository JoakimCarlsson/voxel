//! The pointer-driven edits of the timeline: selecting several keys, dragging
//! them together with snapping, box selection, dragging markers and moving the
//! visible span of the lane.

use voxel_animation::Key;
use voxel_math::{clamp, max};

use super::clip_edit::{find_key, set_key, sort_markers};
use super::state::{KEY_RADIUS, KeyRef, MINIMUM_VISIBLE_SECONDS, ROW_HEIGHT, TimelineState};
use super::timeline::TimelineLane;

/// The nearest a pointer may be to a marker, in pixels, to pick it up.
pub const MARKER_PICK_DISTANCE: f32 = 8.0;
/// The lowest zoom factor.
const MINIMUM_ZOOM: f32 = 0.25;
/// The highest zoom factor.
const MAXIMUM_ZOOM: f32 = 16.0;
/// The zoom factor of one wheel notch.
const WHEEL_ZOOM: f32 = 1.2;
/// The part of the visible span one wheel notch scrolls.
const WHEEL_PAN: f32 = 0.15;

/// A rectangle dragged out over the lanes, in screen coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marquee {
    /// Where the drag began, as x and y.
    pub from: (f32, f32),
    /// Where the pointer is now, as x and y.
    pub to: (f32, f32),
}

impl Marquee {
    /// The left, top, right and bottom edges, ordered.
    pub fn edges(&self) -> (f32, f32, f32, f32) {
        (
            self.from.0.min(self.to.0),
            self.from.1.min(self.to.1),
            self.from.0.max(self.to.0),
            self.from.1.max(self.to.1),
        )
    }
}

/// The keys of one track taken along by a drag, as they were when it began.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupTrack {
    /// The track index.
    track: usize,
    /// Every key of the track before the drag.
    original: Vec<Key>,
    /// The indices in `original` of the keys that move.
    moved: Vec<usize>,
}

/// A drag of every selected key at once, rebuilt from where it began at each
/// step so that it never drifts.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupDrag {
    /// The time of the key the pointer took hold of, before the drag.
    anchor_time: f32,
    /// The key the pointer took hold of.
    grabbed: KeyRef,
    /// The tracks that have moving keys.
    tracks: Vec<GroupTrack>,
}

impl TimelineState {
    /// Whether a key is selected, as the primary key or among the others.
    pub fn is_selected(&self, track: usize, key: usize) -> bool {
        let reference = KeyRef { track, key };
        self.selected == Some(reference) || self.also_selected.contains(&reference)
    }

    /// Every selected key, the primary one first.
    pub fn selection(&self) -> Vec<KeyRef> {
        self.selected
            .into_iter()
            .chain(self.also_selected.iter().copied())
            .collect()
    }

    /// Selects one key and nothing else.
    pub fn select_only(&mut self, key: KeyRef) {
        self.selected = Some(key);
        self.also_selected.clear();
        self.selected_track = Some(key.track);
    }

    /// Adds a key to the selection, or removes it when it is selected.
    pub fn toggle_selected(&mut self, key: KeyRef) {
        let mut all = self.selection();
        if let Some(position) = all.iter().position(|candidate| *candidate == key) {
            all.remove(position);
        } else {
            all.insert(0, key);
        }
        self.set_selection(&all);
    }

    /// Replaces the selection; the first key becomes the primary one.
    pub fn set_selection(&mut self, keys: &[KeyRef]) {
        self.selected = keys.first().copied();
        self.also_selected = keys.iter().skip(1).copied().collect();
        if let Some(primary) = self.selected {
            self.selected_track = Some(primary.track);
        }
    }

    /// Forgets which keys are selected.
    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.also_selected.clear();
    }

    /// Removes every selected key.
    pub fn erase_selection(&mut self) {
        let mut all = self.selection();
        all.sort_by_key(|key| std::cmp::Reverse((key.track, key.key)));
        for reference in all {
            if let Some(track) = self.asset.clip.tracks.get_mut(reference.track)
                && reference.key < track.keys.len()
            {
                track.keys.remove(reference.key);
                self.dirty = true;
            }
        }
        self.clear_selection();
        self.group = None;
    }

    /// Starts dragging the selected keys, taking hold of one of them.
    pub fn begin_group_drag(&mut self, grabbed: KeyRef) {
        let selection = self.selection();
        let Some(anchor_time) = self
            .asset
            .clip
            .tracks
            .get(grabbed.track)
            .and_then(|track| track.keys.get(grabbed.key))
            .map(|key| key.time)
        else {
            return;
        };
        let mut tracks: Vec<GroupTrack> = Vec::new();
        for reference in selection {
            let Some(track) = self.asset.clip.tracks.get(reference.track) else {
                continue;
            };
            if reference.key >= track.keys.len() {
                continue;
            }
            match tracks
                .iter_mut()
                .find(|candidate| candidate.track == reference.track)
            {
                Some(found) => found.moved.push(reference.key),
                None => tracks.push(GroupTrack {
                    track: reference.track,
                    original: track.keys.clone(),
                    moved: vec![reference.key],
                }),
            }
        }
        self.group = Some(GroupDrag {
            anchor_time,
            grabbed,
            tracks,
        });
    }

    /// Moves the dragged keys so that the one taken hold of lands on the
    /// snapped time, keeping the others the same distance from it, and keeps
    /// every key inside the clip.
    pub fn drag_group_to(&mut self, seconds: f32) {
        let target = self.snapped(seconds);
        let duration = self.asset.clip.duration;
        let Some(group) = self.group.clone() else {
            return;
        };
        let mut earliest = f32::MAX;
        let mut latest = f32::MIN;
        let mut count = 0_usize;
        for part in &group.tracks {
            for index in &part.moved {
                let time = part.original[*index].time;
                earliest = earliest.min(time);
                latest = latest.max(time);
                count += 1;
            }
        }
        if count == 0 {
            return;
        }
        let delta = clamp(target - group.anchor_time, -earliest, duration - latest);
        let mut selection: Vec<KeyRef> = Vec::new();
        let mut grabbed_at = None;
        let mut grabbed_time = group.anchor_time;
        for part in &group.tracks {
            let Some(track) = self.asset.clip.tracks.get_mut(part.track) else {
                continue;
            };
            track.keys = part
                .original
                .iter()
                .enumerate()
                .filter(|(index, _)| !part.moved.contains(index))
                .map(|(_, key)| key.clone())
                .collect();
            let mut times = Vec::new();
            for index in &part.moved {
                let mut key = part.original[*index].clone();
                key.time = if count == 1 {
                    clamp(target, 0.0, duration)
                } else {
                    clamp(key.time + delta, 0.0, duration)
                };
                times.push((*index, key.time));
                set_key(track, key);
            }
            for (index, time) in times {
                if let Some(found) = find_key(track, time) {
                    let reference = KeyRef {
                        track: part.track,
                        key: found,
                    };
                    if part.track == group.grabbed.track && index == group.grabbed.key {
                        grabbed_at = Some(reference);
                        grabbed_time = time;
                    } else {
                        selection.push(reference);
                    }
                }
            }
        }
        if let Some(reference) = grabbed_at {
            selection.insert(0, reference);
        }
        self.set_selection(&selection);
        self.playhead = grabbed_time;
        self.playback.playing = false;
        self.dirty = true;
    }

    /// Ends the drag of the selected keys, keeping where they are.
    pub fn end_group_drag(&mut self) {
        self.group = None;
    }

    /// Ends the drag of the selected keys and puts them back.
    pub fn cancel_group_drag(&mut self) {
        let Some(group) = self.group.take() else {
            return;
        };
        let mut selection = Vec::new();
        for part in &group.tracks {
            if let Some(track) = self.asset.clip.tracks.get_mut(part.track) {
                track.keys.clone_from(&part.original);
            }
            for index in &part.moved {
                selection.push(KeyRef {
                    track: part.track,
                    key: *index,
                });
            }
        }
        self.set_selection(&selection);
    }

    /// Selects the keys inside a box dragged over the lanes, `rows_top` being
    /// the screen y of the first track row.
    pub fn select_in_marquee(
        &mut self,
        lane: &TimelineLane,
        rows_top: f32,
        marquee: Marquee,
        additive: bool,
    ) {
        let (left, top, right, bottom) = marquee.edges();
        let mut chosen = if additive {
            self.selection()
        } else {
            Vec::new()
        };
        for (index, track) in self.asset.clip.tracks.iter().enumerate() {
            let row_top = rows_top + (index as f32 * ROW_HEIGHT);
            if row_top > bottom || row_top + ROW_HEIGHT < top {
                continue;
            }
            for (key_index, key) in track.keys.iter().enumerate() {
                let x = lane.x_of(key.time);
                let reference = KeyRef {
                    track: index,
                    key: key_index,
                };
                if x + KEY_RADIUS >= left && x - KEY_RADIUS <= right && !chosen.contains(&reference)
                {
                    chosen.push(reference);
                }
            }
        }
        self.set_selection(&chosen);
    }

    /// The marker nearest to a screen x within the pick distance.
    pub fn nearest_marker(&self, lane: &TimelineLane, x: f32) -> Option<String> {
        let mut nearest = None;
        let mut nearest_distance = MARKER_PICK_DISTANCE;
        for marker in &self.asset.clip.markers {
            let distance = (lane.x_of(marker.time) - x).abs();
            if distance < nearest_distance {
                nearest = Some(marker.name.clone());
                nearest_distance = distance;
            }
        }
        nearest
    }

    /// Moves the marker being dragged to a snapped time.
    pub fn drag_marker_to(&mut self, seconds: f32) {
        let time = self.snapped(seconds);
        let Some(name) = self.marker_drag.clone() else {
            return;
        };
        if let Some(marker) = self
            .asset
            .clip
            .markers
            .iter_mut()
            .find(|marker| marker.name == name)
        {
            marker.time = time;
            sort_markers(&mut self.asset.clip.markers);
            self.dirty = true;
        }
    }

    /// The seconds the lane shows at the current zoom.
    fn visible_seconds(&self) -> f32 {
        max(
            self.asset.clip.duration / max(self.zoom, 0.01),
            MINIMUM_VISIBLE_SECONDS,
        )
    }

    /// Keeps the scroll inside the clip for a lane of a width in pixels.
    pub fn clamp_scroll(&mut self, lane_width: f32) {
        let pixels_per_second = lane_width / self.visible_seconds();
        let latest = max(
            self.asset.clip.duration - (lane_width / max(pixels_per_second, 0.01)),
            0.0,
        );
        self.scroll_seconds = clamp(self.scroll_seconds, 0.0, latest);
    }

    /// Sets the zoom keeping the left edge, as the zoom slider does.
    pub fn set_zoom(&mut self, zoom: f32, lane_width: f32) {
        self.zoom = clamp(zoom, MINIMUM_ZOOM, MAXIMUM_ZOOM);
        self.clamp_scroll(lane_width);
    }

    /// Zooms about the time under a pointer by wheel notches, positive in.
    pub fn zoom_about(&mut self, notches: f32, pointer_x: f32, lane: &TimelineLane) {
        if notches == 0.0 {
            return;
        }
        let pivot = lane.seconds_at(pointer_x);
        let factor = if notches > 0.0 {
            WHEEL_ZOOM
        } else {
            1.0 / WHEEL_ZOOM
        };
        self.zoom = clamp(self.zoom * factor, MINIMUM_ZOOM, MAXIMUM_ZOOM);
        let width = lane.right - lane.left;
        let pixels_per_second = width / self.visible_seconds();
        self.scroll_seconds = pivot - ((pointer_x - lane.left) / max(pixels_per_second, 0.01));
        self.clamp_scroll(width);
    }

    /// Scrolls the lane by wheel notches, positive towards the start.
    pub fn scroll_by_notches(&mut self, notches: f32, lane_width: f32) {
        self.scroll_seconds -= notches * (self.visible_seconds() * WHEEL_PAN);
        self.clamp_scroll(lane_width);
    }

    /// Scrolls the lane by a pointer movement in pixels, as a middle drag does.
    pub fn pan_by_pixels(&mut self, pixels: f32, lane: &TimelineLane) {
        if lane.pixels_per_second > 0.0 {
            self.scroll_seconds -= pixels / lane.pixels_per_second;
        }
        self.clamp_scroll(lane.right - lane.left);
    }

    /// Scrolls to keep the playhead in view while playing.
    pub fn follow_playhead(&mut self, lane_width: f32) {
        if !self.playback.playing {
            return;
        }
        let pixels_per_second = lane_width / self.visible_seconds();
        let shown = lane_width / max(pixels_per_second, 0.01);
        if self.playhead > self.scroll_seconds + shown {
            self.scroll_seconds = self.playhead - (shown * 0.9);
        } else if self.playhead < self.scroll_seconds {
            self.scroll_seconds = self.playhead;
        }
        self.clamp_scroll(lane_width);
    }
}
