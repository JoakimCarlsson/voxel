//! The animation panel's interface: toolbar, track headers, the timeline
//! canvas, the selected key and track editors, and the marker list.

use std::rc::Rc;

use voxel_animation::{Key, Track, TrackKind};
use voxel_gui::{
    Behavior, Corners, Element, FocusId, Gesture, Interactive, Modifiers, ModifiersExt,
    MouseButton, NumberFormat, PaintContext, PhysicalKey, Point, Rect, Response, Rgba, Size,
    Styled, Theme, ValueRange, button, canvas, checkbox, combo, context_menu, drag_value, field,
    h_flex, icon_button, icons, measured, menu_item, menu_separator, property_row, property_table,
    scroll_area, separator_text, slider, text, v_flex, vector_drag,
};

use super::panel::{
    AnimationPanel, EASES, INTERPOLATIONS, LOOP_MODES, Message, TRANSITIONS, vector_array, widget,
};
use super::pose::euler_degrees;
use super::state::{HEADER_WIDTH, KEY_RADIUS, KeyRef, ROW_HEIGHT, RULER_HEIGHT, TimelineState};
use super::timeline::{TimelineLane, tick_spacing};
use crate::app::message::Message as AppMessage;
use crate::app::state::EditorState;
use crate::panels::Message as PanelMessage;
use crate::panels::registry::View;

/// The skip-back glyph of the Lucide font.
const SKIP_BACK: char = '\u{E15F}';
/// The skip-forward glyph of the Lucide font.
const SKIP_FORWARD: char = '\u{E160}';
/// The pause glyph of the Lucide font.
const PAUSE: char = '\u{E12E}';
/// The key glyph of the Lucide font.
const KEY: char = '\u{E0FD}';

/// Wraps a panel message for the application.
pub fn go(message: Message) -> AppMessage {
    AppMessage::Panel(PanelMessage::Animation(message))
}

/// A gesture handler that sends the changed value of a number.
fn on_value(build: impl Fn(f32) -> Message + 'static) -> impl Fn(Gesture<f64>) -> AppMessage {
    move |gesture| match gesture {
        Gesture::Changed(value) => go(build(value as f32)),
        _ => AppMessage::Noop,
    }
}

/// A drag value for a number of the panel.
fn number(
    panel: &AnimationPanel,
    name: &str,
    value: f32,
    speed: f64,
    range: ValueRange,
    format: &str,
    build: impl Fn(f32) -> Message + 'static,
) -> voxel_gui::DragValue<AppMessage> {
    let id = widget(name);
    drag_value(id, panel.drags.get(id), f64::from(value))
        .speed(speed)
        .range(range)
        .format(NumberFormat::parse(format))
        .on_gesture(on_value(build))
}

/// The key of a track kind as the clip file spells it.
const fn kind_key(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Position => "position",
        TrackKind::Rotation => "rotation",
        TrackKind::Scale => "scale",
        TrackKind::Active => "active",
        TrackKind::Event => "event",
    }
}

/// The colour of a track kind.
fn track_color(theme: &Theme, kind: TrackKind) -> Rgba {
    match kind {
        TrackKind::Position => theme.palette.axis_x,
        TrackKind::Rotation => theme.palette.axis_y,
        TrackKind::Scale => theme.accent,
        TrackKind::Active => theme.palette.axis_z,
        TrackKind::Event => theme.palette.warning,
    }
}

/// Builds the animation panel.
pub fn view(state: &EditorState) -> View {
    let panel = &state.animation;
    let theme = &state.theme;
    let timeline = &panel.timeline;
    if timeline.relative.is_empty() {
        let message = if timeline.error.is_empty() {
            "Double-click a .anim clip in the Project panel."
        } else {
            timeline.error.as_str()
        };
        return Box::new(v_flex().p(8.0).child(text(message.to_owned()).secondary()));
    }
    let body = v_flex()
        .p(6.0)
        .gap(6.0)
        .child(transport(panel))
        .child(clip_properties(panel))
        .child(timeline_block(panel, theme))
        .maybe_child(track_editor(panel))
        .maybe_child(key_editor(panel))
        .child(marker_list(panel))
        .children(
            super::state::problems(timeline)
                .into_iter()
                .map(|problem| text(problem).tone(voxel_gui::Tone::Error)),
        );
    let focus = widget("anim.panel");
    let content = measured(panel.body_bounds.clone(), body);
    Box::new(scroll_area(panel.scroll.clone(), v_flex().child(content)).into_focus_root(focus))
}

/// The extension that makes the whole panel one keyboard focus target that
/// answers Ctrl+S and Delete.
trait FocusRoot {
    /// Wraps the area.
    fn into_focus_root(self, id: FocusId) -> Box<dyn Element<AppMessage>>;
}

impl FocusRoot for voxel_gui::ScrollArea<AppMessage> {
    /// Wraps the area in a focusable container with the key handler.
    fn into_focus_root(self, id: FocusId) -> Box<dyn Element<AppMessage>> {
        Box::new(v_flex().h_full().focusable(id).on_key(key_sink).child(self))
    }
}

/// Ctrl+S saves the clip and Delete removes the selected keys.
fn key_sink(event: &voxel_gui::KeyEvent) -> Response<AppMessage> {
    if !event.pressed {
        return Response::Ignored;
    }
    if event.key == PhysicalKey::S && event.modifiers.ctrl() {
        return Response::Message(go(Message::Save));
    }
    if event.key == PhysicalKey::Delete {
        return Response::Message(go(Message::DeleteKeys));
    }
    Response::Ignored
}

/// The transport, time, snap, zoom and file controls.
fn transport(panel: &AnimationPanel) -> impl Element<AppMessage> + use<> {
    let timeline = &panel.timeline;
    let duration = f64::from(timeline.asset.clip.duration);
    let zoom_id = widget("anim.zoom");
    let play_glyph = if timeline.playback.playing {
        PAUSE
    } else {
        icons::PLAY
    };
    let tool = |glyph: char, tip: &str, message: Message| {
        icon_button::<AppMessage>(glyph)
            .on_click(go(message))
            .tooltip(tip)
    };
    h_flex()
        .items_center()
        .gap(4.0)
        .child(tool(SKIP_BACK, "To start", Message::ToStart))
        .child(tool(icons::CHEVRON_LEFT, "Step back", Message::StepBack))
        .child(tool(play_glyph, "Play or pause", Message::TogglePlay))
        .child(tool(icons::STOP, "Stop and rewind", Message::Stop))
        .child(tool(
            icons::CHEVRON_RIGHT,
            "Step forward",
            Message::StepForward,
        ))
        .child(tool(SKIP_FORWARD, "To end", Message::ToEnd))
        .child(
            number(
                panel,
                "anim.time",
                timeline.playhead,
                0.01,
                ValueRange::between(0.0, duration),
                "%.3fs",
                Message::SetTime,
            )
            .w(96.0),
        )
        .child(checkbox("Snap", timeline.snap).on_toggle(|snap| go(Message::SetSnap(snap))))
        .child(
            number(
                panel,
                "anim.step",
                timeline.asset.step_seconds,
                0.001,
                ValueRange::between(0.001, 1.0),
                "%.3f",
                Message::SetStep,
            )
            .w(72.0)
            .tooltip("Editing step in seconds"),
        )
        .child(
            slider::<AppMessage>(
                zoom_id,
                panel.drags.get(zoom_id),
                f64::from(timeline.zoom),
                0.25,
                16.0,
            )
            .format(NumberFormat::parse("%.2fx"))
            .on_gesture(on_value(Message::SetZoom))
            .w(120.0),
        )
        .child(text(timeline.relative.clone()).secondary())
        .when(timeline.dirty, |row| {
            row.child(text("*").tone(voxel_gui::Tone::Warning))
        })
        .child(
            button::<AppMessage>("Save")
                .icon(icons::SAVE)
                .on_click(go(Message::Save)),
        )
        .child(
            button::<AppMessage>("Revert")
                .icon(icons::RESET)
                .on_click(go(Message::Revert)),
        )
        .child(
            button::<AppMessage>("Key all tracks")
                .icon(KEY)
                .disabled(timeline.asset.clip.tracks.is_empty())
                .on_click(go(Message::KeyAll))
                .tooltip("Key every track at the playhead from the selected entity"),
        )
}

/// The name, duration and loop mode of the clip.
fn clip_properties(panel: &AnimationPanel) -> impl Element<AppMessage> + use<> {
    let timeline = &panel.timeline;
    let loop_index = LOOP_MODES
        .iter()
        .position(|mode| *mode == timeline.asset.clip.loop_mode);
    let loop_id = widget("anim.loop");
    h_flex()
        .items_center()
        .gap(6.0)
        .child(text("Name").secondary())
        .child(
            field::<AppMessage>(widget("anim.name"), panel.name_field.clone())
                .on_commit(|name| go(Message::SetName(name.to_owned())))
                .w(160.0),
        )
        .child(text("Duration").secondary())
        .child(
            number(
                panel,
                "anim.duration",
                timeline.asset.clip.duration,
                0.05,
                ValueRange::between(0.05, 600.0),
                "%.2f",
                Message::SetDuration,
            )
            .w(80.0),
        )
        .child(text("Loop").secondary())
        .child(
            combo::<AppMessage, _>(
                loop_id,
                panel.combos.get(loop_id),
                ["None", "Linear", "Ping-pong"],
                loop_index,
            )
            .on_select(|index| go(Message::SetLoop(index)))
            .w(110.0),
        )
}

/// The add-track control, the track headers and the timeline canvas.
fn timeline_block(panel: &AnimationPanel, theme: &Theme) -> impl Element<AppMessage> + use<> {
    let timeline = &panel.timeline;
    let add_id = widget("anim.add_track");
    let rows = timeline.asset.clip.tracks.len();
    let height = RULER_HEIGHT + (rows as f32 * ROW_HEIGHT);
    let mut headers = v_flex().w(HEADER_WIDTH).child(
        h_flex()
            .h(RULER_HEIGHT)
            .items_center()
            .px(6.0)
            .child(text(format!("{rows} tracks")).secondary()),
    );
    for (index, track) in timeline.asset.clip.tracks.iter().enumerate() {
        headers = headers.child(track_header(panel, theme, index, track));
    }
    let snapshot = LaneSnapshot {
        timeline: timeline.clone(),
        theme: theme.clone(),
    };
    let lane = canvas::<AppMessage>(Size::new(200.0, height), move |cx, bounds| {
        paint_lane(cx, bounds, &snapshot);
    })
    .grow()
    .h(height);
    let lane = context_menu(
        panel.menus.get(widget("anim.lane_menu")),
        measured(panel.lane_bounds.clone(), lane),
        vec![
            menu_item("Delete key", go(Message::DeleteKeys)).enabled(timeline.selected.is_some()),
            menu_item(
                "Key at playhead",
                go(Message::KeyTrack(timeline.selected_track.unwrap_or(0))),
            )
            .enabled(timeline.selected_track.is_some()),
        ],
        AppMessage::Noop,
    )
    .on_open(|at| go(Message::LaneMenu(at)));
    v_flex()
        .gap(4.0)
        .child(
            h_flex()
                .items_center()
                .gap(8.0)
                .child(
                    combo::<AppMessage, _>(
                        add_id,
                        panel.combos.get(add_id),
                        ["Position", "Rotation", "Scale", "Active", "Event"],
                        None,
                    )
                    .placeholder("+ Add Track")
                    .on_select(|index| go(Message::AddTrack(index)))
                    .w(130.0),
                )
                .child(
                    text("double-click a lane to key it, drag keys to retime, Delete removes")
                        .disabled(),
                ),
        )
        .child(h_flex().child(headers).child(lane))
}

/// The header of a track row.
fn track_header(
    panel: &AnimationPanel,
    theme: &Theme,
    index: usize,
    track: &Track,
) -> impl Element<AppMessage> + use<> {
    let color = track_color(theme, track.kind);
    let selected = panel.timeline.selected_track == Some(index);
    let palette = theme.palette;
    let dot = canvas::<AppMessage>(Size::new(16.0, ROW_HEIGHT), move |cx, bounds| {
        diamond(cx, bounds.center(), 5.0, color, palette.border);
    });
    let label = format!(
        "{}  {}",
        kind_key(track.kind),
        if track.target.is_empty() {
            "(player)"
        } else {
            track.target.as_str()
        }
    );
    let row = h_flex()
        .h(ROW_HEIGHT)
        .items_center()
        .gap(4.0)
        .px(4.0)
        .bg(if index.is_multiple_of(2) {
            palette.panel_background
        } else {
            palette.window_background
        })
        .when(selected, |row| row.bg(theme.selection))
        .on_click(go(Message::SelectTrack(index)))
        .child(
            checkbox::<AppMessage>("", track.enabled)
                .on_toggle(move |enabled| go(Message::SetEnabled(index, enabled))),
        )
        .child(
            button::<AppMessage>("+Key")
                .flat()
                .on_click(go(Message::KeyTrack(index)))
                .tooltip("Key this track at the playhead"),
        )
        .child(dot)
        .child(text(label).truncate().grow());
    let mut items = vec![menu_item("Key at playhead", go(Message::KeyTrack(index)))];
    items.push(menu_separator());
    for (position, name) in ["Nearest", "Linear", "Cubic"].iter().enumerate() {
        items.push(
            menu_item(
                format!("Interpolation: {name}"),
                go(Message::SetInterpolation(index, position)),
            )
            .checked(INTERPOLATIONS[position] == track.interpolation),
        );
    }
    items.push(menu_separator());
    items.push(menu_item("Remove track", go(Message::RemoveTrack(index))));
    context_menu(
        panel
            .menus
            .get(FocusId::named("anim.track").indexed(index as u64)),
        row,
        items,
        AppMessage::Noop,
    )
    .on_open(move |_| go(Message::SelectTrack(index)))
}

/// What the lane painter needs of the panel.
struct LaneSnapshot {
    /// The clip with its view, playhead and selection.
    timeline: TimelineState,
    /// The look.
    theme: Theme,
}

/// Draws a filled, outlined diamond.
fn diamond<M>(cx: &mut PaintContext<'_, M>, centre: Point, radius: f32, fill: Rgba, outline: Rgba) {
    let points = [
        Point::new(centre.x, centre.y - radius),
        Point::new(centre.x + radius, centre.y),
        Point::new(centre.x, centre.y + radius),
        Point::new(centre.x - radius, centre.y),
    ];
    cx.polygon(&points, fill);
    cx.polyline(&points, outline, 1.5, true);
}

/// The behaviour of the lane: clicks, drags, the wheel and the middle-button
/// pan.
fn lane_behavior(wheel_line: f32) -> (Behavior<AppMessage>, Behavior<AppMessage>) {
    let lane = Behavior::<AppMessage> {
        click: Some(Rc::new(|event| {
            Some(go(Message::LaneClick {
                at: event.position,
                shift: event.modifiers.shift(),
                clicks: event.clicks,
            }))
        })),
        double_click: Some(Rc::new(|event| {
            Some(go(Message::LaneDouble(event.position)))
        })),
        drag: Some(Rc::new(|event| {
            Some(go(Message::LaneDrag {
                phase: event.phase,
                start: event.start,
                at: event.position,
                shift: event.modifiers.contains(Modifiers::SHIFT),
            }))
        })),
        wheel: Some(Rc::new(move |event| {
            Response::Message(go(Message::LaneWheel {
                notches: event.delta.y / wheel_line,
                x: event.position.x,
                ctrl: event.modifiers.ctrl(),
            }))
        })),
        ..Behavior::default()
    };
    let pan = Behavior::<AppMessage> {
        drag: Some(Rc::new(|event| {
            Some(go(Message::LanePan {
                phase: event.phase,
                delta: event.delta.x,
            }))
        })),
        drag_button: MouseButton::Middle,
        drag_threshold: Some(0.0),
        ..Behavior::default()
    };
    (lane, pan)
}

/// Paints the ruler, rows, keys, markers, playhead and selection box, and
/// registers the lane's regions.
fn paint_lane(cx: &mut PaintContext<'_, AppMessage>, bounds: Rect, snapshot: &LaneSnapshot) {
    let timeline = &snapshot.timeline;
    let theme = &snapshot.theme;
    let palette = theme.palette;
    let lane = timeline.lane_for(bounds.left(), bounds.width());
    let small = theme.small();
    let top = bounds.top();
    let bottom = bounds.bottom();
    let (lane_behavior, pan_behavior) = lane_behavior(theme.metrics.wheel_line);
    cx.begin_region(bounds, lane_behavior);
    cx.begin_region(bounds, pan_behavior);
    cx.end_region();

    cx.fill_rect(
        Rect::from_xywh(bounds.left(), top, bounds.width(), RULER_HEIGHT),
        palette.title_bar,
    );
    paint_ticks(cx, &lane, top, small, &palette);
    let end = lane.x_of(timeline.asset.clip.duration);
    if end > lane.left && end < lane.right {
        cx.line(
            Point::new(end, top),
            Point::new(end, top + RULER_HEIGHT),
            palette.text_disabled,
            1.0,
        );
    }
    for (index, track) in timeline.asset.clip.tracks.iter().enumerate() {
        paint_row(
            cx,
            &lane,
            theme,
            timeline,
            index,
            track,
            top + RULER_HEIGHT + (index as f32 * ROW_HEIGHT),
        );
    }
    for marker in &timeline.asset.clip.markers {
        let x = lane.x_of(marker.time);
        if x < lane.left || x > lane.right {
            continue;
        }
        cx.line(
            Point::new(x, top),
            Point::new(x, bottom),
            palette.axis_y,
            1.0,
        );
        cx.draw_text(
            Point::new(x + 3.0, top + RULER_HEIGHT - 14.0),
            &marker.name,
            small,
            palette.axis_y,
        );
    }
    let x = lane.x_of(timeline.playhead);
    if x >= lane.left && x <= lane.right {
        cx.line(Point::new(x, top), Point::new(x, bottom), theme.accent, 2.0);
        cx.triangle(
            Point::new(x - 5.0, top),
            Point::new(x + 5.0, top),
            Point::new(x, top + 8.0),
            theme.accent,
        );
    }
    if let Some(marquee) = timeline.marquee {
        let (left, marquee_top, right, marquee_bottom) = marquee.edges();
        let rect = Rect::from_xywh(
            left,
            marquee_top,
            right - left,
            marquee_bottom - marquee_top,
        );
        cx.fill_rect(rect, theme.selection);
        cx.stroke_rect(rect, theme.accent, 1.0, Corners::ZERO);
    }
    cx.end_region();
}

/// Paints the ruler's tick marks and their times.
fn paint_ticks<M>(
    cx: &mut PaintContext<'_, M>,
    lane: &TimelineLane,
    top: f32,
    small: voxel_gui::FontStyle,
    palette: &voxel_gui::Palette,
) {
    let spacing = tick_spacing(lane.pixels_per_second);
    let first = (lane.seconds_at_left / spacing).floor() * spacing;
    let last = lane.seconds_at(lane.right);
    let ticks = ((last - first) / spacing).ceil() as i32 + 1;
    for tick in 0..ticks.max(0) {
        let at = first + (tick as f32 * spacing);
        let x = lane.x_of(at);
        if x < lane.left - 1.0 || x > lane.right {
            continue;
        }
        cx.line(
            Point::new(x, top + 9.0),
            Point::new(x, top + RULER_HEIGHT),
            palette.border,
            1.0,
        );
        cx.draw_text(
            Point::new(x + 4.0, top + 4.0),
            &format!("{at:.2}"),
            small,
            palette.text_secondary,
        );
    }
}

/// Paints one track row: its background, the segments between keys and the
/// keys.
fn paint_row<M>(
    cx: &mut PaintContext<'_, M>,
    lane: &TimelineLane,
    theme: &Theme,
    timeline: &TimelineState,
    index: usize,
    track: &Track,
    row_top: f32,
) {
    let palette = theme.palette;
    let background = if index.is_multiple_of(2) {
        palette.panel_background
    } else {
        palette.window_background
    };
    cx.fill_rect(
        Rect::from_xywh(lane.left, row_top, lane.right - lane.left, ROW_HEIGHT),
        background,
    );
    cx.line(
        Point::new(lane.left, row_top + ROW_HEIGHT),
        Point::new(lane.right, row_top + ROW_HEIGHT),
        palette.border,
        1.0,
    );
    let middle = row_top + (ROW_HEIGHT * 0.5);
    let color = track_color(theme, track.kind);
    for pair in track.keys.windows(2) {
        let from = lane.x_of(pair[0].time);
        let to = lane.x_of(pair[1].time);
        if to < lane.left || from > lane.right {
            continue;
        }
        cx.line(
            Point::new(from.max(lane.left), middle),
            Point::new(to.min(lane.right), middle),
            color,
            2.0,
        );
    }
    for (key_index, key) in track.keys.iter().enumerate() {
        let x = lane.x_of(key.time);
        if x < lane.left - KEY_RADIUS || x > lane.right + KEY_RADIUS {
            continue;
        }
        let chosen = timeline.is_selected(index, key_index);
        diamond(
            cx,
            Point::new(x, middle),
            if chosen { KEY_RADIUS + 1.5 } else { KEY_RADIUS },
            if chosen { theme.accent } else { color },
            if chosen { palette.text } else { palette.border },
        );
    }
}

/// The properties of the selected track.
fn track_editor(panel: &AnimationPanel) -> Option<Box<dyn Element<AppMessage>>> {
    let timeline = &panel.timeline;
    let index = timeline.selected_track?;
    let track = timeline.asset.clip.tracks.get(index)?;
    let interpolation_id = widget("anim.interpolation");
    let selected = INTERPOLATIONS
        .iter()
        .position(|candidate| *candidate == track.interpolation);
    let rows = vec![
        property_row(
            "Interpolation",
            combo::<AppMessage, _>(
                interpolation_id,
                panel.combos.get(interpolation_id),
                ["Nearest", "Linear", "Cubic"],
                selected,
            )
            .on_select(move |position| go(Message::SetInterpolation(index, position))),
        ),
        property_row(
            "Target",
            field::<AppMessage>(widget("anim.target"), panel.target_field(index))
                .placeholder("(player)")
                .on_commit(move |target| go(Message::SetTarget(index, target.to_owned()))),
        ),
    ];
    Some(Box::new(
        v_flex()
            .child(separator_text(format!(
                "Track {} ({})",
                index,
                kind_key(track.kind)
            )))
            .child(property_table(rows))
            .child(
                button::<AppMessage>("Remove track")
                    .icon(icons::TRASH)
                    .on_click(go(Message::RemoveTrack(index))),
            ),
    ))
}

/// The editor of the selected key.
fn key_editor(panel: &AnimationPanel) -> Option<Box<dyn Element<AppMessage>>> {
    let timeline = &panel.timeline;
    let selected = timeline.selected?;
    let track = timeline.asset.clip.tracks.get(selected.track)?;
    let key = track.keys.get(selected.key)?;
    let mut rows = vec![property_row(
        "Time",
        number(
            panel,
            "anim.key_time",
            key.time,
            0.01,
            ValueRange::between(0.0, f64::from(timeline.asset.clip.duration)),
            "%.3f",
            Message::KeyTime,
        ),
    )];
    rows.extend(value_rows(panel, track.kind, selected, key));
    if track.kind != TrackKind::Event {
        rows.push(easing_row(
            panel,
            "Transition",
            "anim.transition",
            &["Linear", "Sine", "Quad", "Cubic", "Expo", "Circ", "Back"],
            TRANSITIONS
                .iter()
                .position(|candidate| *candidate == key.easing.transition),
            Message::KeyTransition,
        ));
        rows.push(easing_row(
            panel,
            "Ease",
            "anim.ease",
            &["In", "Out", "In-out", "Out-in"],
            EASES
                .iter()
                .position(|candidate| *candidate == key.easing.ease),
            Message::KeyEase,
        ));
    }
    Some(Box::new(
        v_flex()
            .child(separator_text("Key"))
            .child(property_table(rows))
            .child(
                h_flex()
                    .gap(6.0)
                    .child(
                        button::<AppMessage>("Delete key")
                            .icon(icons::TRASH)
                            .on_click(go(Message::DeleteKeys)),
                    )
                    .child(
                        button::<AppMessage>("Key from selection")
                            .icon(KEY)
                            .on_click(go(Message::KeyFromSelection)),
                    ),
            ),
    ))
}

/// A row with a combo over a fixed list of names.
fn easing_row(
    panel: &AnimationPanel,
    label: &str,
    name: &str,
    names: &[&str],
    selected: Option<usize>,
    build: impl Fn(usize) -> Message + 'static,
) -> voxel_gui::PropertyRow<AppMessage> {
    let id = widget(name);
    property_row(
        label,
        combo::<AppMessage, _>(id, panel.combos.get(id), names.iter().copied(), selected)
            .on_select(move |position| go(build(position))),
    )
}

/// The value rows of a key by the kind of its track.
fn value_rows(
    panel: &AnimationPanel,
    kind: TrackKind,
    selected: KeyRef,
    key: &Key,
) -> Vec<voxel_gui::PropertyRow<AppMessage>> {
    let handles =
        |name: &str| [0_u64, 1, 2].map(|axis| panel.drags.get(widget(name).indexed(axis)));
    match kind {
        TrackKind::Position | TrackKind::Scale => {
            let label = if kind == TrackKind::Position {
                "Position"
            } else {
                "Scale"
            };
            vec![property_row(
                label,
                vector_drag::<AppMessage>(
                    widget("anim.vector"),
                    handles("anim.vector"),
                    vector_array(key.vector),
                )
                .speed(0.01)
                .on_gesture(|axis, gesture| {
                    on_value(move |value| Message::KeyVector(axis, value))(gesture)
                }),
            )]
        }
        TrackKind::Rotation => {
            let euler = euler_degrees(key.rotation);
            vec![property_row(
                "Rotation",
                vector_drag::<AppMessage>(
                    widget("anim.euler"),
                    handles("anim.euler"),
                    vector_array(euler),
                )
                .speed(0.5)
                .on_gesture(|axis, gesture| {
                    on_value(move |value| Message::KeyEuler(axis, value))(gesture)
                }),
            )]
        }
        TrackKind::Active => vec![property_row(
            "Active",
            checkbox::<AppMessage>("", key.flag).on_toggle(|flag| go(Message::KeyFlag(flag))),
        )],
        TrackKind::Event => vec![property_row(
            "Event",
            field::<AppMessage>(
                widget("anim.event"),
                panel.event_field_for_key(selected, &key.event),
            )
            .on_change(|name| go(Message::KeyEvent(name.to_owned()))),
        )],
    }
}

/// The marker name field, the add button and the list of markers.
fn marker_list(panel: &AnimationPanel) -> impl Element<AppMessage> + use<> {
    let timeline = &panel.timeline;
    let mut list = v_flex().gap(3.0).child(separator_text("Markers")).child(
        h_flex()
            .items_center()
            .gap(6.0)
            .child(
                field::<AppMessage>(widget("anim.marker_name"), panel.marker_field.clone())
                    .placeholder("marker name")
                    .on_change(|name| go(Message::SetMarkerName(name.to_owned())))
                    .on_commit(|_| go(Message::MarkPlayhead))
                    .w(160.0),
            )
            .child(
                button::<AppMessage>("Mark playhead")
                    .disabled(timeline.marker_name.is_empty())
                    .on_click(go(Message::MarkPlayhead)),
            ),
    );
    for (index, marker) in timeline.asset.clip.markers.iter().enumerate() {
        list = list.child(
            h_flex()
                .items_center()
                .gap(6.0)
                .child(button::<AppMessage>("Go").on_click(go(Message::GoMarker(index))))
                .child(
                    icon_button::<AppMessage>(icons::TRASH)
                        .on_click(go(Message::DeleteMarker(index))),
                )
                .child(
                    number(
                        panel,
                        &format!("anim.marker_time.{index}"),
                        marker.time,
                        0.01,
                        ValueRange::between(0.0, f64::from(timeline.asset.clip.duration)),
                        "%.2fs",
                        move |seconds| Message::RetimeMarker(index, seconds),
                    )
                    .w(72.0),
                )
                .child(text(marker.name.clone())),
        );
    }
    list
}
