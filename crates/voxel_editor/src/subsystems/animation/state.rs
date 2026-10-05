//! The state of the animation panel and every edit it makes to the open clip.

use voxel_animation::{
    Interpolation, Key, Marker, Track, TrackKind, sample_flag, sample_rotation, sample_vector,
};
use voxel_document::ClipAsset;
use voxel_math::{Quat, Vec3, clamp, max};

use super::clip_edit::{erase_marker, set_key, set_marker, sort_markers};
use super::interaction::{GroupDrag, Marquee};
use super::timeline::{
    KeySlot, PlaybackState, SnapGrid, TimelineLane, advance_playhead, snap_seconds,
};

/// The width of the track header column in pixels.
pub const HEADER_WIDTH: f32 = 224.0;
/// The height of a track row in pixels.
pub const ROW_HEIGHT: f32 = 24.0;
/// The height of the time ruler in pixels.
pub const RULER_HEIGHT: f32 = 26.0;
/// The radius of a key marker in pixels, which is also half its pick distance.
pub const KEY_RADIUS: f32 = 5.5;
/// The shortest span the lane may show, in seconds.
pub const MINIMUM_VISIBLE_SECONDS: f32 = 0.25;
/// The narrowest lane in pixels.
pub const MINIMUM_LANE_WIDTH: f32 = 96.0;
/// The lowest zoom factor.
const MINIMUM_ZOOM: f32 = 0.25;
/// The highest zoom factor.
const MAXIMUM_ZOOM: f32 = 16.0;
/// The zoom factor of one wheel notch with Ctrl held.
const WHEEL_ZOOM: f32 = 1.2;
/// The smallest step the transport moves by, in seconds.
const MINIMUM_STEP: f32 = 0.001;

/// A key addressed by track and key index.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyRef {
    /// The track index.
    pub track: usize,
    /// The key index within the track.
    pub key: usize,
}

/// The pose of the entity a key is taken from, as plain data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodePose {
    /// The local translation.
    pub origin: Vec3,
    /// The local rotation.
    pub rotation: Quat,
    /// The local scale.
    pub scale: Vec3,
    /// Whether the entity is active.
    pub active: bool,
}

/// The clip the panel was asked to open, standing in for the C++ global.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipRequest {
    /// The project-relative path wanted; empty when none.
    wanted: String,
    /// Whether the panel is to be shown.
    show: bool,
}

impl ClipRequest {
    /// Requests a clip and, when the path is not empty, asks for the panel to
    /// be shown.
    pub fn open(&mut self, relative: &str) {
        self.wanted = relative.to_owned();
        if !relative.is_empty() {
            self.show = true;
        }
    }

    /// Returns the pending clip request, empty once the panel has taken it.
    pub fn requested(&self) -> &str {
        &self.wanted
    }

    /// Takes the pending request, leaving none.
    pub fn take(&mut self) -> Option<String> {
        if self.wanted.is_empty() {
            None
        } else {
            Some(std::mem::take(&mut self.wanted))
        }
    }

    /// Takes the request to show the panel, clearing it.
    pub fn take_show(&mut self) -> bool {
        std::mem::take(&mut self.show)
    }
}

/// The open clip with its playback, view, selection and edit state.
#[derive(Clone, Debug)]
pub struct TimelineState {
    /// The clip being edited.
    pub asset: ClipAsset,
    /// The project-relative path of the clip; empty when none is open.
    pub relative: String,
    /// The last load or save error.
    pub error: String,
    /// Whether the clip has unsaved changes.
    pub dirty: bool,
    /// Whether times snap to the clip step.
    pub snap: bool,
    /// The playhead in seconds.
    pub playhead: f32,
    /// Playing flag and direction.
    pub playback: PlaybackState,
    /// The zoom factor of the lane.
    pub zoom: f32,
    /// The time at the left of the lane.
    pub scroll_seconds: f32,
    /// The selected key.
    pub selected: Option<KeyRef>,
    /// The key being dragged.
    pub dragging: Option<KeyRef>,
    /// The keys selected besides the primary one.
    pub also_selected: Vec<KeyRef>,
    /// The drag of the selected keys in progress.
    pub group: Option<GroupDrag>,
    /// The box being dragged out to select keys.
    pub marquee: Option<Marquee>,
    /// The name of the marker being dragged.
    pub marker_drag: Option<String>,
    /// The track whose properties are shown.
    pub selected_track: Option<usize>,
    /// The text of the marker name field.
    pub marker_name: String,
}

impl Default for TimelineState {
    /// No clip open, snapping on, zoom 1.
    fn default() -> Self {
        Self {
            asset: ClipAsset::default(),
            relative: String::new(),
            error: String::new(),
            dirty: false,
            snap: true,
            playhead: 0.0,
            playback: PlaybackState::default(),
            zoom: 1.0,
            scroll_seconds: 0.0,
            selected: None,
            dragging: None,
            also_selected: Vec::new(),
            group: None,
            marquee: None,
            marker_drag: None,
            selected_track: None,
            marker_name: String::new(),
        }
    }
}

impl TimelineState {
    /// Opens a loaded clip, resetting playback, scroll and selection.
    pub fn load(&mut self, relative: &str, asset: ClipAsset) {
        self.reset_for(relative);
        self.asset = asset;
    }

    /// Records a failed load: nothing stays open and the error is kept.
    pub fn load_failed(&mut self, error: &str) {
        self.reset_for("");
        self.asset = ClipAsset::default();
        error.clone_into(&mut self.error);
    }

    /// Resets playback, scroll, selection and the error for a clip path.
    fn reset_for(&mut self, relative: &str) {
        self.error.clear();
        self.dirty = false;
        self.playback.playing = false;
        self.playhead = 0.0;
        self.playback.direction = 1.0;
        self.scroll_seconds = 0.0;
        self.selected = None;
        self.dragging = None;
        self.also_selected.clear();
        self.group = None;
        self.marquee = None;
        self.marker_drag = None;
        self.selected_track = None;
        relative.clone_into(&mut self.relative);
    }

    /// Marks a successful save.
    pub fn saved(&mut self) {
        self.dirty = false;
    }

    /// Snaps a time using the clip's step and the snap setting.
    pub fn snapped(&self, seconds: f32) -> f32 {
        snap_seconds(
            seconds,
            SnapGrid {
                step_seconds: self.asset.step_seconds,
                duration_seconds: self.asset.clip.duration,
                snap: self.snap,
            },
        )
    }

    /// Advances the playhead by playback time.
    pub fn advance(&mut self, delta_seconds: f32) {
        self.playhead = advance_playhead(
            self.playhead,
            delta_seconds,
            &self.asset.clip,
            &mut self.playback,
        );
    }

    /// The transport step, at least a millisecond.
    fn step(&self) -> f32 {
        max(self.asset.step_seconds, MINIMUM_STEP)
    }

    /// Jumps the playhead to the start.
    pub fn to_start(&mut self) {
        self.playhead = 0.0;
    }

    /// Steps the playhead back by one snapped step.
    pub fn step_back(&mut self) {
        self.playhead = self.snapped(self.playhead - self.step());
    }

    /// Steps the playhead forward by one snapped step.
    pub fn step_forward(&mut self) {
        self.playhead = self.snapped(self.playhead + self.step());
    }

    /// Jumps the playhead to the end of the clip.
    pub fn to_end(&mut self) {
        self.playhead = self.asset.clip.duration;
    }

    /// Toggles between playing and paused.
    pub fn toggle_playing(&mut self) {
        self.playback.playing = !self.playback.playing;
    }

    /// Stops, rewinds and faces forwards; the caller restores the preview.
    pub fn stop(&mut self) {
        self.playback.playing = false;
        self.playhead = 0.0;
        self.playback.direction = 1.0;
    }

    /// Sets the playhead from the time field, stopping playback.
    pub fn set_playhead(&mut self, seconds: f32) {
        self.playhead = clamp(seconds, 0.0, self.asset.clip.duration);
        self.playback.playing = false;
    }

    /// Scrubs the playhead to a snapped time, stopping playback.
    pub fn scrub(&mut self, seconds: f32) {
        self.playhead = self.snapped(seconds);
        self.playback.playing = false;
    }

    /// Sets the editing step from its field.
    pub fn set_step(&mut self, seconds: f32) {
        self.asset.step_seconds = seconds;
        self.dirty = true;
    }

    /// Sets the clip name.
    pub fn set_name(&mut self, name: &str) {
        name.clone_into(&mut self.asset.name);
        self.dirty = true;
    }

    /// Sets the clip duration.
    pub fn set_duration(&mut self, seconds: f32) {
        self.asset.clip.duration = seconds;
        self.dirty = true;
    }

    /// Sets the clip loop mode.
    pub fn set_loop_mode(&mut self, mode: voxel_animation::LoopMode) {
        self.asset.clip.loop_mode = mode;
        self.dirty = true;
    }

    /// Appends an empty track of a kind.
    pub fn add_track(&mut self, kind: TrackKind) {
        self.asset.clip.tracks.push(Track {
            kind,
            interpolation: Interpolation::Linear,
            target: String::new(),
            enabled: true,
            keys: Vec::new(),
        });
        self.dirty = true;
    }

    /// Removes a track and clears the selection and drag.
    pub fn remove_track(&mut self, index: usize) {
        if index >= self.asset.clip.tracks.len() {
            return;
        }
        self.asset.clip.tracks.remove(index);
        self.selected = None;
        self.dragging = None;
        self.also_selected.clear();
        self.group = None;
        self.selected_track = None;
        self.dirty = true;
    }

    /// Enables or disables a track.
    pub fn set_track_enabled(&mut self, index: usize, enabled: bool) {
        if let Some(track) = self.asset.clip.tracks.get_mut(index) {
            track.enabled = enabled;
            self.dirty = true;
        }
    }

    /// Sets the interpolation of a track.
    pub fn set_track_interpolation(&mut self, index: usize, interpolation: Interpolation) {
        if let Some(track) = self.asset.clip.tracks.get_mut(index) {
            track.interpolation = interpolation;
            self.dirty = true;
        }
    }

    /// Sets the target path of a track.
    pub fn set_track_target(&mut self, index: usize, target: &str) {
        if let Some(track) = self.asset.clip.tracks.get_mut(index) {
            target.clone_into(&mut track.target);
            self.dirty = true;
        }
    }

    /// Inserts or replaces a key on a track and selects it. The value comes
    /// from the pose of the selected entity when there is one, otherwise from
    /// sampling the track; the time is snapped.
    pub fn insert_key(&mut self, slot: KeySlot, node: Option<NodePose>) {
        let time = self.snapped(slot.time);
        let Some(track) = self.asset.clip.tracks.get_mut(slot.track) else {
            return;
        };
        let mut key = Key {
            time,
            ..Key::default()
        };
        match track.kind {
            TrackKind::Position => {
                key.vector = node.map_or_else(
                    || sample_vector(&track.keys, track.interpolation, time, Vec3::default()),
                    |pose| pose.origin,
                );
            }
            TrackKind::Rotation => {
                key.rotation = node.map_or_else(
                    || sample_rotation(&track.keys, track.interpolation, time, Quat::IDENTITY),
                    |pose| pose.rotation,
                );
            }
            TrackKind::Scale => {
                key.vector = node.map_or_else(
                    || {
                        sample_vector(
                            &track.keys,
                            track.interpolation,
                            time,
                            TrackKind::Scale.rest_vector(),
                        )
                    },
                    |pose| pose.scale,
                );
            }
            TrackKind::Active => {
                key.flag =
                    node.map_or_else(|| sample_flag(&track.keys, time, true), |pose| pose.active);
            }
            TrackKind::Event => "event".clone_into(&mut key.event),
        }
        let index = set_key(track, key);
        self.selected = Some(KeyRef {
            track: slot.track,
            key: index,
        });
        self.also_selected.clear();
        self.dirty = true;
    }

    /// Keys every track at the playhead.
    pub fn key_all_tracks(&mut self, node: Option<NodePose>) {
        for track in 0..self.asset.clip.tracks.len() {
            self.insert_key(
                KeySlot {
                    track,
                    time: self.playhead,
                },
                node,
            );
        }
    }

    /// Removes the selected key and clears the selection.
    pub fn erase_selected(&mut self) {
        let Some(selected) = self.selected else {
            return;
        };
        let Some(track) = self.asset.clip.tracks.get_mut(selected.track) else {
            return;
        };
        if selected.key >= track.keys.len() {
            return;
        }
        track.keys.remove(selected.key);
        self.selected = None;
        self.also_selected.clear();
        self.dirty = true;
    }

    /// Returns the selected key, clearing a selection that points nowhere
    /// when its track exists but the key does not.
    pub fn selected_key(&mut self) -> Option<(&Track, &Key)> {
        let selected = self.selected?;
        let track = self.asset.clip.tracks.get(selected.track)?;
        if selected.key >= track.keys.len() {
            self.selected = None;
            return None;
        }
        Some((track, &track.keys[selected.key]))
    }

    /// Mutates the selected key and marks the clip dirty.
    pub fn edit_selected_key(&mut self, edit: impl FnOnce(&mut Key)) {
        let Some(selected) = self.selected else {
            return;
        };
        if let Some(key) = self
            .asset
            .clip
            .tracks
            .get_mut(selected.track)
            .and_then(|track| track.keys.get_mut(selected.key))
        {
            edit(key);
            self.dirty = true;
        }
    }

    /// Retimes the selected key to a snapped time, reselecting it and moving
    /// the playhead onto it.
    pub fn retime_selected(&mut self, seconds: f32) {
        let time = self.snapped(seconds);
        let Some(selected) = self.selected else {
            return;
        };
        let Some(track) = self.asset.clip.tracks.get_mut(selected.track) else {
            return;
        };
        if selected.key >= track.keys.len() {
            return;
        }
        let mut moved = track.keys.remove(selected.key);
        moved.time = time;
        let index = set_key(track, moved);
        self.selected = Some(KeyRef {
            track: selected.track,
            key: index,
        });
        self.also_selected.clear();
        self.playhead = track.keys[index].time;
        self.dirty = true;
    }

    /// Finds the key of a track nearest to a screen x within twice the key
    /// radius.
    pub fn nearest_key(&self, track: usize, lane: &TimelineLane, x: f32) -> Option<usize> {
        let keys = &self.asset.clip.tracks.get(track)?.keys;
        let mut nearest = None;
        let mut nearest_distance = KEY_RADIUS * 2.0;
        for (index, key) in keys.iter().enumerate() {
            let distance = (lane.x_of(key.time) - x).abs();
            if distance < nearest_distance {
                nearest = Some(index);
                nearest_distance = distance;
            }
        }
        nearest
    }

    /// Selects a key on click, starts dragging it, moves the playhead to it and
    /// stops playback.
    pub fn press_key(&mut self, track: usize, key: usize) {
        let Some(time) = self
            .asset
            .clip
            .tracks
            .get(track)
            .and_then(|lane| lane.keys.get(key))
            .map(|key| key.time)
        else {
            return;
        };
        let reference = KeyRef { track, key };
        self.selected = Some(reference);
        self.also_selected.clear();
        self.dragging = Some(reference);
        self.playhead = time;
        self.playback.playing = false;
    }

    /// Selects a key on right click, for its context menu.
    pub fn select_key(&mut self, track: usize, key: usize) {
        self.also_selected.clear();
        self.selected = Some(KeyRef { track, key });
    }

    /// Handles a double click on a lane: keys it at the clicked time when no key
    /// is near.
    pub fn double_click_lane(
        &mut self,
        track: usize,
        nearest: Option<usize>,
        seconds: f32,
        node: Option<NodePose>,
    ) {
        if nearest.is_none() {
            self.insert_key(
                KeySlot {
                    track,
                    time: seconds,
                },
                node,
            );
        }
    }

    /// Drags the key being dragged on a track to a snapped time, keeping it
    /// selected with the playhead on it.
    pub fn drag_to(&mut self, track: usize, seconds: f32) {
        let time = self.snapped(seconds);
        let Some(dragging) = self.dragging else {
            return;
        };
        if dragging.track != track {
            return;
        }
        let Some(lane) = self.asset.clip.tracks.get_mut(track) else {
            return;
        };
        if dragging.key >= lane.keys.len() {
            return;
        }
        let mut moved = lane.keys.remove(dragging.key);
        moved.time = time;
        let index = set_key(lane, moved);
        let reference = KeyRef { track, key: index };
        self.dragging = Some(reference);
        self.selected = Some(reference);
        self.also_selected.clear();
        self.playhead = lane.keys[index].time;
        self.dirty = true;
    }

    /// Ends a key drag.
    pub fn release_drag(&mut self) {
        self.dragging = None;
    }

    /// Adds the named marker at the snapped playhead and clears the name field;
    /// does nothing without a name.
    pub fn mark_playhead(&mut self) {
        if self.marker_name.is_empty() {
            return;
        }
        let marker = Marker {
            name: std::mem::take(&mut self.marker_name),
            time: self.snapped(self.playhead),
        };
        set_marker(&mut self.asset.clip.markers, marker);
        self.dirty = true;
    }

    /// Moves the playhead onto a marker and stops playback.
    pub fn go_to_marker(&mut self, index: usize) {
        if let Some(marker) = self.asset.clip.markers.get(index) {
            self.playhead = marker.time;
            self.playback.playing = false;
        }
    }

    /// Removes the marker at an index.
    pub fn delete_marker(&mut self, index: usize) {
        let Some(name) = self
            .asset
            .clip
            .markers
            .get(index)
            .map(|marker| marker.name.clone())
        else {
            return;
        };
        erase_marker(&mut self.asset.clip.markers, &name);
        self.dirty = true;
    }

    /// Retimes the marker at an index to a snapped time and re-sorts.
    pub fn retime_marker(&mut self, index: usize, seconds: f32) {
        let time = self.snapped(seconds);
        if let Some(marker) = self.asset.clip.markers.get_mut(index) {
            marker.time = time;
            sort_markers(&mut self.asset.clip.markers);
            self.dirty = true;
        }
    }

    /// The lane for a given left edge and width, from the zoom and scroll
    /// state alone: nothing is changed, and the scroll is clamped for display.
    pub fn lane_for(&self, left: f32, lane_width: f32) -> TimelineLane {
        let duration = self.asset.clip.duration;
        let visible_seconds = max(duration / max(self.zoom, 0.01), MINIMUM_VISIBLE_SECONDS);
        let pixels_per_second = lane_width / visible_seconds;
        let latest = max(duration - (lane_width / max(pixels_per_second, 0.01)), 0.0);
        TimelineLane {
            left,
            right: left + lane_width,
            seconds_at_left: clamp(self.scroll_seconds, 0.0, latest),
            pixels_per_second,
        }
    }

    /// Computes the lane for a frame: sizes it from the available width, applies
    /// the wheel (Ctrl zooms about the pointer, otherwise scrolls), follows the
    /// playhead while playing and clamps the scroll.
    pub fn fit_lane(
        &mut self,
        start_x: f32,
        available_width: f32,
        wheel: Option<Wheel>,
    ) -> TimelineLane {
        let duration = self.asset.clip.duration;
        let lane_width = max(available_width - HEADER_WIDTH, MINIMUM_LANE_WIDTH);
        let visible_seconds = max(duration / max(self.zoom, 0.01), MINIMUM_VISIBLE_SECONDS);
        let left = start_x + HEADER_WIDTH;
        let mut lane = TimelineLane {
            left,
            right: left + lane_width,
            seconds_at_left: self.scroll_seconds,
            pixels_per_second: lane_width / visible_seconds,
        };
        if let Some(wheel) = wheel.filter(|wheel| wheel.amount != 0.0) {
            if wheel.ctrl {
                let pivot = lane.seconds_at(wheel.mouse_x);
                let factor = if wheel.amount > 0.0 {
                    WHEEL_ZOOM
                } else {
                    1.0 / WHEEL_ZOOM
                };
                self.zoom = clamp(self.zoom * factor, MINIMUM_ZOOM, MAXIMUM_ZOOM);
                let widened = max(duration / max(self.zoom, 0.01), MINIMUM_VISIBLE_SECONDS);
                lane.pixels_per_second = lane_width / widened;
                self.scroll_seconds =
                    pivot - ((wheel.mouse_x - lane.left) / max(lane.pixels_per_second, 0.01));
            } else {
                self.scroll_seconds -= wheel.amount * (visible_seconds * 0.15);
            }
        }
        if self.playback.playing {
            let shown = lane_width / max(lane.pixels_per_second, 0.01);
            if self.playhead > self.scroll_seconds + shown {
                self.scroll_seconds = self.playhead - (shown * 0.9);
            } else if self.playhead < self.scroll_seconds {
                self.scroll_seconds = self.playhead;
            }
        }
        self.scroll_seconds = clamp(
            self.scroll_seconds,
            0.0,
            max(
                duration - (lane_width / max(lane.pixels_per_second, 0.01)),
                0.0,
            ),
        );
        lane.seconds_at_left = self.scroll_seconds;
        lane
    }
}

/// The wheel input over the lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    /// The wheel notches this frame, positive upwards.
    pub amount: f32,
    /// The pointer x in pixels.
    pub mouse_x: f32,
    /// Whether Ctrl is held.
    pub ctrl: bool,
}

/// The problems of the open clip, each as a sentence.
pub fn problems(state: &TimelineState) -> Vec<String> {
    voxel_document::validate_clip(&state.asset)
}
