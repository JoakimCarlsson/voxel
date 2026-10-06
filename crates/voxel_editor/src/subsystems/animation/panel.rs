//! The animation panel's state, its messages and what they do to the open clip,
//! the stage preview and the project files.

use std::cell::RefCell;
use std::collections::HashMap;

use voxel_animation::{Ease, Easing, Interpolation, LoopMode, TrackKind, Transition};
use voxel_authoring::document::Document;
use voxel_document::{
    Guid, builtin_schema::ANIMATION_PLAYER, ensure_asset_meta, load_asset_meta, read_clip_text,
    read_text_file, replace_file, write_clip_text,
};
use voxel_gui::{
    Bounds, ComboState, DragPhase, DragState, FieldHandle, FocusId, MenuState, Point, ScrollHandle,
    States, bounds_cell, field_state, scroll_state,
};
use voxel_math::Vec3;
use voxel_stage::Context;

use super::interaction::Marquee;
use super::pose::{StagePose, euler_degrees, node_pose, rotation_from_euler_degrees};
use super::preview::{PlayerCandidate, apply_pose, player_node};
use super::state::{
    ClipRequest, HEADER_WIDTH, KeyRef, MINIMUM_LANE_WIDTH, NodePose, ROW_HEIGHT, RULER_HEIGHT,
    TimelineState,
};
use crate::app::actions::EditorAction;
use crate::app::context::EditorContext;
use crate::app::state::EditorState;

/// The loop modes in the order the combo lists them.
pub const LOOP_MODES: [LoopMode; 3] = [LoopMode::None, LoopMode::Linear, LoopMode::PingPong];
/// The track kinds in the order the add-track combo lists them.
pub const TRACK_KINDS: [TrackKind; 5] = [
    TrackKind::Position,
    TrackKind::Rotation,
    TrackKind::Scale,
    TrackKind::Active,
    TrackKind::Event,
];
/// The interpolations in the order the combo lists them.
pub const INTERPOLATIONS: [Interpolation; 3] = [
    Interpolation::Nearest,
    Interpolation::Linear,
    Interpolation::Cubic,
];
/// The transitions in the order the combo lists them.
pub const TRANSITIONS: [Transition; 7] = [
    Transition::Linear,
    Transition::Sine,
    Transition::Quad,
    Transition::Cubic,
    Transition::Expo,
    Transition::Circ,
    Transition::Back,
];
/// The eases in the order the combo lists them.
pub const EASES: [Ease; 4] = [Ease::In, Ease::Out, Ease::InOut, Ease::OutIn];

/// A message of the animation panel.
#[derive(Clone, Debug)]
pub enum Message {
    /// Nothing.
    Noop,
    /// Opens the clip at a project-relative path and shows the panel.
    OpenClip(String),
    /// Jumps the playhead to the start.
    ToStart,
    /// Steps the playhead back.
    StepBack,
    /// Plays or pauses.
    TogglePlay,
    /// Stops and rewinds.
    Stop,
    /// Steps the playhead forward.
    StepForward,
    /// Jumps the playhead to the end.
    ToEnd,
    /// Sets the playhead from the time field.
    SetTime(f32),
    /// Turns snapping on or off.
    SetSnap(bool),
    /// Sets the editing step.
    SetStep(f32),
    /// Sets the zoom factor.
    SetZoom(f32),
    /// Saves the clip.
    Save,
    /// Loads the clip from disk again.
    Revert,
    /// Keys every track at the playhead.
    KeyAll,
    /// Sets the clip name.
    SetName(String),
    /// Sets the clip duration.
    SetDuration(f32),
    /// Sets the loop mode by position in [`LOOP_MODES`].
    SetLoop(usize),
    /// Adds a track of the kind at a position in [`TRACK_KINDS`].
    AddTrack(usize),
    /// Removes a track.
    RemoveTrack(usize),
    /// Chooses the track whose properties are shown.
    SelectTrack(usize),
    /// Enables or disables a track.
    SetEnabled(usize, bool),
    /// Keys a track at the playhead.
    KeyTrack(usize),
    /// Sets the interpolation of a track by position in [`INTERPOLATIONS`].
    SetInterpolation(usize, usize),
    /// Sets the target path of a track.
    SetTarget(usize, String),
    /// A press and release on the lane.
    LaneClick {
        /// The pointer.
        at: Point,
        /// Whether Shift is held.
        shift: bool,
        /// How many presses in a row.
        clicks: u32,
    },
    /// A double click on the lane.
    LaneDouble(Point),
    /// The lane's context menu opened at a point.
    LaneMenu(Point),
    /// A step of a primary-button drag on the lane.
    LaneDrag {
        /// The stage.
        phase: DragPhase,
        /// Where it began.
        start: Point,
        /// Where the pointer is.
        at: Point,
        /// Whether Shift is held.
        shift: bool,
    },
    /// A step of a middle-button drag on the lane.
    LanePan {
        /// The stage.
        phase: DragPhase,
        /// The movement since the last step.
        delta: f32,
    },
    /// The wheel over the lane.
    LaneWheel {
        /// The notches, positive upwards.
        notches: f32,
        /// The pointer x.
        x: f32,
        /// Whether Ctrl is held.
        ctrl: bool,
    },
    /// Removes the selected keys.
    DeleteKeys,
    /// Keys the selected key's track at the playhead from the selected entity.
    KeyFromSelection,
    /// Retimes the selected key.
    KeyTime(f32),
    /// Sets one component of the selected key's vector.
    KeyVector(usize, f32),
    /// Sets one Euler angle of the selected key's rotation, in degrees.
    KeyEuler(usize, f32),
    /// Sets the flag of the selected key.
    KeyFlag(bool),
    /// Sets the event name of the selected key.
    KeyEvent(String),
    /// Sets the transition of the selected key by position in [`TRANSITIONS`].
    KeyTransition(usize),
    /// Sets the ease of the selected key by position in [`EASES`].
    KeyEase(usize),
    /// Sets the text of the marker name field.
    SetMarkerName(String),
    /// Adds a marker at the playhead.
    MarkPlayhead,
    /// Moves the playhead to a marker.
    GoMarker(usize),
    /// Removes a marker.
    DeleteMarker(usize),
    /// Retimes a marker.
    RetimeMarker(usize, f32),
}

/// What the animation panel keeps between frames.
pub struct AnimationPanel {
    /// The open clip with its playback, view and selection.
    pub timeline: TimelineState,
    /// The clip the rest of the editor asked to open.
    pub request: ClipRequest,
    /// The document nodes the preview currently poses.
    posed: Vec<Guid>,
    /// Where the lane was painted last frame.
    pub lane_bounds: Bounds,
    /// Where the panel body was painted last frame.
    pub body_bounds: Bounds,
    /// The scroll of the panel body.
    pub scroll: ScrollHandle,
    /// The states of the drag values and sliders.
    pub drags: States<DragState>,
    /// The states of the combos.
    pub combos: States<ComboState>,
    /// The states of the context menus.
    pub menus: States<MenuState>,
    /// The clip name field.
    pub name_field: FieldHandle,
    /// The marker name field.
    pub marker_field: FieldHandle,
    /// The target path fields of the tracks.
    target_fields: RefCell<HashMap<usize, FieldHandle>>,
    /// The key field text of an event key.
    pub event_field: FieldHandle,
    /// The key the event field was last filled for.
    event_field_for: RefCell<Option<KeyRef>>,
}

impl Default for AnimationPanel {
    /// A panel with no clip open.
    fn default() -> Self {
        Self::new()
    }
}

impl AnimationPanel {
    /// A panel with no clip open.
    pub fn new() -> Self {
        Self {
            timeline: TimelineState::default(),
            request: ClipRequest::default(),
            posed: Vec::new(),
            lane_bounds: bounds_cell(),
            body_bounds: bounds_cell(),
            scroll: scroll_state(),
            drags: States::new(),
            combos: States::new(),
            menus: States::new(),
            name_field: field_state("", false),
            marker_field: field_state("", false),
            target_fields: RefCell::new(HashMap::new()),
            event_field: field_state("", false),
            event_field_for: RefCell::new(None),
        }
    }

    /// The text field of the target of a track, filled with it when new.
    pub fn target_field(&self, track: usize) -> FieldHandle {
        let target = self
            .timeline
            .asset
            .clip
            .tracks
            .get(track)
            .map(|found| found.target.clone())
            .unwrap_or_default();
        self.target_fields
            .borrow_mut()
            .entry(track)
            .or_insert_with(|| field_state(target, false))
            .clone()
    }

    /// The text field of the selected event key, refilled when another key is
    /// selected.
    pub fn event_field_for_key(&self, key: KeyRef, text: &str) -> FieldHandle {
        let mut current = self.event_field_for.borrow_mut();
        if *current != Some(key) {
            *current = Some(key);
            self.event_field.borrow_mut().edit.set_text(text);
        }
        self.event_field.clone()
    }

    /// Forgets the fields that mirror the clip.
    fn reset_fields(&self) {
        self.target_fields.borrow_mut().clear();
        *self.event_field_for.borrow_mut() = None;
        self.name_field
            .borrow_mut()
            .edit
            .set_text(&self.timeline.asset.name);
        self.marker_field.borrow_mut().edit.set_text("");
    }

    /// The lane of the last painted frame.
    pub fn lane(&self) -> super::timeline::TimelineLane {
        let bounds = self.lane_bounds.get();
        self.timeline.lane_for(bounds.left(), bounds.width())
    }

    /// The width of the lane of the last painted frame.
    fn lane_width(&self) -> f32 {
        let width = self.lane_bounds.get().width();
        if width > 0.0 {
            width
        } else {
            let body = self.body_bounds.get().width() - HEADER_WIDTH;
            body.max(MINIMUM_LANE_WIDTH)
        }
    }
}

/// The id of a text or value widget of the panel.
pub const fn widget(name: &str) -> FocusId {
    FocusId::named(name)
}

/// The pose of the primary selected node of the current document.
fn selected_pose(context: &EditorContext) -> Option<NodePose> {
    let document = context.documents.current()?;
    let node = document.selection().primary();
    if !node.valid() {
        return None;
    }
    node_pose(&document.content().entities, node)
}

/// The animation players of a document and the clips they list.
fn players_of(document: &Document) -> Vec<PlayerCandidate> {
    document
        .content()
        .entities
        .iter()
        .filter_map(|entity| {
            let player = entity.find_component(ANIMATION_PLAYER)?;
            let clips = player
                .properties
                .iter()
                .find(|entry| entry.key == "clips")?
                .value
                .items
                .iter()
                .map(|item| item.asset.asset)
                .collect();
            Some(PlayerCandidate {
                entity: entity.id,
                clips,
            })
        })
        .collect()
}

/// Opens the clips the Project panel asked for and leaves the other requests
/// queued for the panels they belong to.
fn serve_open_requests(state: &mut EditorState) {
    use crate::panels::open_request::{OpenRequest, request, take_requests};
    for queued in take_requests() {
        match queued {
            OpenRequest::Animation(path) => open_clip(state, &path),
            other => request(other),
        }
    }
}

/// Opens a clip by its project-relative path, showing the panel.
pub fn open_clip(state: &mut EditorState, relative: &str) {
    state.animation.request.open(relative);
}

/// Loads the clip at a project-relative path, restoring the preview first.
fn load(state: &mut EditorState, relative: &str) {
    restore_preview(state);
    let path = state.context.assets.root().join(relative);
    let loaded = read_text_file(&path).and_then(|text| read_clip_text(&text));
    match loaded {
        Ok(mut asset) => {
            asset.id = load_asset_meta(&path)
                .ok()
                .flatten()
                .map_or(Guid::NONE, |meta| meta.id);
            if asset.name.is_empty() {
                asset.name = path
                    .file_stem()
                    .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
            }
            state.animation.timeline.load(relative, asset);
        }
        Err(problem) => state.animation.timeline.load_failed(&problem),
    }
    state.animation.reset_fields();
}

/// Writes the open clip and tells the project about it.
fn save(state: &mut EditorState) {
    let panel = &state.animation;
    let relative = panel.timeline.relative.clone();
    if relative.is_empty() {
        return;
    }
    let path = state.context.assets.root().join(&relative);
    let text = write_clip_text(&panel.timeline.asset);
    let backup = state.context.backup_directory();
    let backup = (!backup.as_os_str().is_empty()).then_some(backup);
    let saved = replace_file(&path, text.as_bytes(), backup.as_deref())
        .and_then(|()| ensure_asset_meta(&path, false).map(|_| ()));
    match saved {
        Ok(()) => {
            state.context.assets.forget(&relative);
            state.context.assets.rescan();
            state.context.project_tree.scan();
            state.animation.timeline.saved();
            state.context.console.success(format!("Saved {relative}"));
        }
        Err(problem) => {
            state.context.console.error(problem.clone());
            state.animation.timeline.error = problem;
        }
    }
}

/// Puts the nodes the preview posed back to what the document says.
fn restore_preview(state: &mut EditorState) {
    if state.animation.posed.is_empty() {
        return;
    }
    let posed = std::mem::take(&mut state.animation.posed);
    let EditorContext {
        documents,
        registry,
        assets,
        ..
    } = &mut state.context;
    let (Some(document), Some(library)) = (documents.current(), assets.library_mut()) else {
        return;
    };
    let mut adapters = Context {
        assets: library,
        registry,
    };
    for node in posed {
        let _ = state.session.preview.sync_node(
            &mut state.session.stage,
            &mut adapters,
            document.content(),
            node,
        );
    }
}

/// Poses the stage at the playhead on the entity whose player uses the clip.
fn apply_preview(state: &mut EditorState) {
    let Some(document) = state.context.documents.current() else {
        return;
    };
    let timeline = &state.animation.timeline;
    let node = player_node(
        true,
        timeline.asset.id,
        document.selection().primary(),
        &players_of(document),
    );
    let Some(owner) = state.session.preview.entity_for(node) else {
        return;
    };
    let mut stage = StagePose {
        stage: &mut state.session.stage,
        preview: &state.session.preview,
    };
    apply_pose(
        &mut stage,
        owner,
        &timeline.asset.clip,
        timeline.playhead,
        &mut state.animation.posed,
    );
}

/// The per-frame work of the panel: takes a requested clip, plays the
/// playhead and poses the preview.
pub fn tick(state: &mut EditorState) {
    serve_open_requests(state);
    if let Some(relative) = state.animation.request.take() {
        load(state, &relative);
    }
    if state.animation.request.take_show() {
        let panel = voxel_gui::PanelId::new("animation");
        state.dock.reopen(&panel);
        state.dock.activate(&panel);
    }
    if state.animation.timeline.relative.is_empty() {
        return;
    }
    let delta = state.frame.delta_seconds;
    state.animation.timeline.advance(delta);
    let width = state.animation.lane_width();
    state.animation.timeline.follow_playhead(width);
    restore_preview(state);
    apply_preview(state);
}

/// Applies a message of the panel.
pub fn update(state: &mut EditorState, message: Message) {
    match message {
        Message::OpenClip(relative) => open_clip(state, &relative),
        Message::Save => {
            state.context.actions.withdraw(EditorAction::SaveDocument);
            if state.animation.timeline.dirty {
                save(state);
            }
        }
        Message::Revert => {
            let relative = state.animation.timeline.relative.clone();
            if !relative.is_empty() {
                load(state, &relative);
            }
        }
        Message::Stop => {
            state.animation.timeline.stop();
            restore_preview(state);
        }
        Message::KeyAll => {
            let pose = selected_pose(&state.context);
            state.animation.timeline.key_all_tracks(pose);
        }
        Message::KeyTrack(track) => {
            let pose = selected_pose(&state.context);
            let playhead = state.animation.timeline.playhead;
            state.animation.timeline.insert_key(
                super::timeline::KeySlot {
                    track,
                    time: playhead,
                },
                pose,
            );
        }
        Message::KeyFromSelection => {
            let pose = selected_pose(&state.context);
            let timeline = &mut state.animation.timeline;
            if let Some(selected) = timeline.selected {
                let playhead = timeline.playhead;
                timeline.insert_key(
                    super::timeline::KeySlot {
                        track: selected.track,
                        time: playhead,
                    },
                    pose,
                );
            }
        }
        Message::LaneDouble(at) => {
            let pose = selected_pose(&state.context);
            lane_double(&mut state.animation, at, pose);
        }
        Message::SetName(name) => state.animation.timeline.set_name(&name),
        other => update_timeline(&mut state.animation, other),
    }
}

/// Handles the messages that touch only the timeline state.
fn update_timeline(panel: &mut AnimationPanel, message: Message) {
    let width = panel.lane_width();
    let lane = panel.lane();
    let top = panel.lane_bounds.get().top();
    let timeline = &mut panel.timeline;
    match message {
        Message::ToStart => timeline.to_start(),
        Message::StepBack => timeline.step_back(),
        Message::TogglePlay => timeline.toggle_playing(),
        Message::StepForward => timeline.step_forward(),
        Message::ToEnd => timeline.to_end(),
        Message::SetTime(seconds) => timeline.set_playhead(seconds),
        Message::SetSnap(snap) => timeline.snap = snap,
        Message::SetStep(seconds) => timeline.set_step(seconds),
        Message::SetZoom(zoom) => timeline.set_zoom(zoom, width),
        Message::SetDuration(seconds) => timeline.set_duration(seconds),
        Message::SetLoop(index) => {
            if let Some(mode) = LOOP_MODES.get(index) {
                timeline.set_loop_mode(*mode);
            }
        }
        Message::AddTrack(index) => {
            if let Some(kind) = TRACK_KINDS.get(index) {
                timeline.add_track(*kind);
            }
        }
        Message::RemoveTrack(index) => {
            timeline.remove_track(index);
            panel.target_fields.borrow_mut().clear();
        }
        Message::SelectTrack(index) => timeline.selected_track = Some(index),
        Message::SetEnabled(index, enabled) => timeline.set_track_enabled(index, enabled),
        Message::SetInterpolation(track, index) => {
            if let Some(interpolation) = INTERPOLATIONS.get(index) {
                timeline.set_track_interpolation(track, *interpolation);
            }
        }
        Message::SetTarget(track, target) => timeline.set_track_target(track, &target),
        Message::LaneClick { at, shift, clicks } => {
            lane_click(timeline, &lane, top, at, shift, clicks)
        }
        Message::LaneMenu(at) => lane_menu(timeline, &lane, top, at),
        Message::LaneDrag {
            phase,
            start,
            at,
            shift,
        } => lane_drag(timeline, &lane, top, phase, start, at, shift),
        Message::LanePan { phase, delta } => {
            if phase == DragPhase::Move {
                timeline.pan_by_pixels(delta, &lane);
            }
        }
        Message::LaneWheel { notches, x, ctrl } => {
            if ctrl {
                timeline.zoom_about(notches, x, &lane);
            } else {
                timeline.scroll_by_notches(notches, width);
            }
        }
        Message::DeleteKeys => timeline.erase_selection(),
        Message::KeyTime(seconds) => timeline.retime_selected(seconds),
        Message::KeyVector(axis, value) => timeline.edit_selected_key(|key| match axis {
            0 => key.vector.x = value,
            1 => key.vector.y = value,
            _ => key.vector.z = value,
        }),
        Message::KeyEuler(axis, value) => timeline.edit_selected_key(|key| {
            let mut euler = euler_degrees(key.rotation);
            match axis {
                0 => euler.x = value,
                1 => euler.y = value,
                _ => euler.z = value,
            }
            key.rotation = rotation_from_euler_degrees(euler);
        }),
        Message::KeyFlag(flag) => timeline.edit_selected_key(|key| key.flag = flag),
        Message::KeyEvent(name) => timeline.edit_selected_key(|key| key.event = name),
        Message::KeyTransition(index) => {
            if let Some(transition) = TRANSITIONS.get(index) {
                timeline.edit_selected_key(|key| {
                    key.easing = Easing {
                        transition: *transition,
                        ..key.easing
                    };
                });
            }
        }
        Message::KeyEase(index) => {
            if let Some(ease) = EASES.get(index) {
                timeline.edit_selected_key(|key| {
                    key.easing = Easing {
                        ease: *ease,
                        ..key.easing
                    };
                });
            }
        }
        Message::SetMarkerName(name) => timeline.marker_name = name,
        Message::MarkPlayhead => {
            timeline.mark_playhead();
            panel.marker_field.borrow_mut().edit.set_text("");
        }
        Message::GoMarker(index) => timeline.go_to_marker(index),
        Message::DeleteMarker(index) => timeline.delete_marker(index),
        Message::RetimeMarker(index, seconds) => timeline.retime_marker(index, seconds),
        _ => {}
    }
}

/// The track row under a screen y, when it is on a row.
fn row_at(timeline: &TimelineState, lane_top: f32, y: f32) -> Option<usize> {
    let offset = y - lane_top - RULER_HEIGHT;
    if offset < 0.0 {
        return None;
    }
    let row = (offset / ROW_HEIGHT) as usize;
    (row < timeline.asset.clip.tracks.len()).then_some(row)
}

/// The key under a point of the lane.
fn key_at(
    timeline: &TimelineState,
    panel_top: f32,
    lane: &super::timeline::TimelineLane,
    at: Point,
) -> Option<KeyRef> {
    let track = row_at(timeline, panel_top, at.y)?;
    let key = timeline.nearest_key(track, lane, at.x)?;
    Some(KeyRef { track, key })
}

/// A primary click on the lane: selects the key under it, toggling with Shift,
/// or clears the selection on empty space; the ruler scrubs.
fn lane_click(
    timeline: &mut TimelineState,
    lane: &super::timeline::TimelineLane,
    top: f32,
    at: Point,
    shift: bool,
    clicks: u32,
) {
    if clicks > 1 {
        return;
    }
    if at.y < top + RULER_HEIGHT {
        timeline.scrub(lane.seconds_at(at.x));
        return;
    }
    if let Some(row) = row_at(timeline, top, at.y) {
        timeline.selected_track = Some(row);
    }
    match key_at(timeline, top, lane, at) {
        Some(found) if shift => timeline.toggle_selected(found),
        Some(found) => {
            timeline.press_key(found.track, found.key);
            timeline.dragging = None;
            timeline.select_only(found);
        }
        None => timeline.clear_selection(),
    }
}

/// A double click on the lane keys the track under it unless a key is there.
fn lane_double(panel: &mut AnimationPanel, at: Point, pose: Option<NodePose>) {
    let lane = panel.lane();
    let top = panel.lane_bounds.get().top();
    let timeline = &mut panel.timeline;
    let Some(track) = row_at(timeline, top, at.y) else {
        return;
    };
    let nearest = timeline.nearest_key(track, &lane, at.x);
    timeline.double_click_lane(track, nearest, lane.seconds_at(at.x), pose);
}

/// The lane's context menu opening: selects what is under the pointer.
fn lane_menu(
    timeline: &mut TimelineState,
    lane: &super::timeline::TimelineLane,
    top: f32,
    at: Point,
) {
    if let Some(row) = row_at(timeline, top, at.y) {
        timeline.selected_track = Some(row);
    }
    if let Some(found) = key_at(timeline, top, lane, at)
        && !timeline.is_selected(found.track, found.key)
    {
        timeline.select_only(found);
    }
}

/// A step of a primary drag on the lane: a marker, the playhead, keys or a box.
fn lane_drag(
    timeline: &mut TimelineState,
    lane: &super::timeline::TimelineLane,
    top: f32,
    phase: DragPhase,
    start: Point,
    at: Point,
    shift: bool,
) {
    let seconds = lane.seconds_at(at.x);
    match phase {
        DragPhase::Start => {
            timeline.playback.playing = false;
            if start.y < top + RULER_HEIGHT {
                timeline.marker_drag = timeline.nearest_marker(lane, start.x);
                if timeline.marker_drag.is_none() {
                    timeline.scrub(seconds);
                }
            } else if let Some(found) = key_at(timeline, top, lane, start) {
                if shift {
                    timeline.toggle_selected(found);
                } else if !timeline.is_selected(found.track, found.key) {
                    timeline.select_only(found);
                }
                timeline.begin_group_drag(found);
                timeline.drag_group_to(seconds);
            } else {
                timeline.marquee = Some(Marquee {
                    from: (start.x, start.y),
                    to: (at.x, at.y),
                });
            }
        }
        DragPhase::Move => {
            if timeline.marker_drag.is_some() {
                timeline.drag_marker_to(seconds);
            } else if timeline.group.is_some() {
                timeline.drag_group_to(seconds);
            } else if let Some(marquee) = timeline.marquee.as_mut() {
                marquee.to = (at.x, at.y);
                let marquee = *marquee;
                timeline.select_in_marquee(lane, top + RULER_HEIGHT, marquee, shift);
            } else {
                timeline.scrub(seconds);
            }
        }
        DragPhase::End => {
            timeline.marker_drag = None;
            timeline.marquee = None;
            timeline.end_group_drag();
        }
        DragPhase::Cancel => {
            timeline.marker_drag = None;
            timeline.marquee = None;
            timeline.cancel_group_drag();
        }
    }
}

/// The vector components of a key as an array.
pub fn vector_array(vector: Vec3) -> [f64; 3] {
    [
        f64::from(vector.x),
        f64::from(vector.y),
        f64::from(vector.z),
    ]
}
