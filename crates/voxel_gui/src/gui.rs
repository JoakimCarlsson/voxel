//! The driver: feeds window events to the regions the last frame painted and
//! paints the next frame.
//!
//! A [`Gui`] keeps what survives between frames: the pointer, the press being
//! held, the drag being carried, keyboard focus, the tooltip timer and the
//! regions of the last painted frame. [`Gui::event`] routes one
//! [`voxel_window::Event`] to those regions and returns the messages their
//! handlers produced; [`Gui::frame`] rebuilds the tree from the caller's state,
//! paints it and leaves the draw output for the renderer.

use std::any::Any;
use std::rc::Rc;
use std::time::Duration;

use voxel_window::{Event, EventKind};

use crate::behavior::{DragSource, Ghost, Handler};
use crate::draw::{DrawList, DrawOutput, RectStyle};
use crate::element::{Element, InputView, PaintContext};
use crate::geometry::{Point, Rect, Size};
use crate::input::{
    Clipboard, CursorShape, DragEvent, DragPhase, FileDropEvent, FocusId, KeyEvent, Modifiers,
    ModifiersExt, MouseButton, PhysicalKey, PointerEvent, Response, Shortcut, WheelEvent,
};
use crate::popup::{Placement, place};
use crate::region::FrameSink;
use crate::text::{FontFamily, FontStyle, TextSystem};
use crate::theme::Theme;

/// How long two presses may be apart to be a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);
/// How far two presses may be apart to be a double click, in logical pixels.
const DOUBLE_CLICK_DISTANCE: f32 = 5.0;
/// The widest a tooltip grows before its text wraps.
const TOOLTIP_WIDTH: f32 = 320.0;
/// How far a tooltip sits from the pointer.
const TOOLTIP_OFFSET: Point = Point::new(12.0, 20.0);
/// How far the drag ghost sits from the pointer.
const GHOST_OFFSET: Point = Point::new(14.0, 14.0);
/// How many frames a focus request waits for its element to appear.
const FOCUS_REQUEST_FRAMES: u8 = 3;

/// The atlas pixels to upload before drawing a frame.
#[derive(Clone, Copy, Debug)]
pub struct AtlasUpdate<'a> {
    /// The width and height in pixels.
    pub extent: u32,
    /// The RGBA pixels, row by row.
    pub pixels: &'a [u8],
}

/// A press being held, and what it may turn into.
struct Press<M> {
    /// The button held.
    button: MouseButton,
    /// Where it went down.
    start: Point,
    /// Where the pointer was at the last drag event.
    last: Point,
    /// The region it went down on, as an index of the frame it was painted in.
    region: usize,
    /// The drag handler of that region, if the button drags.
    drag: Option<Handler<DragEvent, M>>,
    /// How far the pointer moves before a drag starts.
    threshold: f32,
    /// Whether the drag has started.
    drag_started: bool,
    /// What may be picked up.
    source: Option<DragSource>,
    /// Whether the press turned into a carried payload.
    carrying: bool,
    /// The modifiers at the press.
    modifiers: Modifiers,
    /// The number of presses in a row this one is.
    clicks: u32,
}

/// The previous press, for finding double clicks.
#[derive(Clone, Copy)]
struct ClickRecord {
    /// When it was.
    time: Duration,
    /// Where it was.
    position: Point,
    /// The button.
    button: MouseButton,
    /// The count it reached.
    count: u32,
}

/// A payload being carried by the pointer.
struct Carry {
    /// The payload.
    payload: Rc<dyn Any>,
    /// What is drawn beside the pointer.
    ghost: Ghost,
    /// The region it would drop on.
    target: Option<usize>,
}

/// The tooltip the pointer is resting on.
struct TooltipTimer {
    /// The region the tooltip belongs to.
    region: usize,
    /// What it says.
    text: Rc<str>,
    /// When the pointer came to rest.
    since: Duration,
}

/// The driver of one window's interface.
pub struct Gui<M> {
    /// The tokens frames are painted from.
    theme: Theme,
    /// Fonts, atlas and shaped runs.
    text: TextSystem,
    /// The primitives of the frame being painted.
    list: DrawList,
    /// The last finished frame.
    output: DrawOutput,
    /// The regions the last frame painted.
    sink: FrameSink<M>,
    /// Chords that send messages wherever the focus is.
    shortcuts: Vec<Shortcut<M>>,
    /// The clipboard.
    clipboard: Clipboard,
    /// The time of the current event or frame.
    now: Duration,
    /// The window in logical pixels.
    viewport: Size,
    /// The display scale factor.
    scale: f32,
    /// Where the pointer is.
    pointer: Option<Point>,
    /// The modifiers held as of the last event.
    modifiers: Modifiers,
    /// The topmost region under the pointer.
    hover: Option<usize>,
    /// The hovered region and its ancestors.
    hover_chain: Vec<usize>,
    /// The hover handlers of the regions the pointer is in.
    hover_handlers: Vec<(usize, Handler<bool, M>)>,
    /// The press being held.
    press: Option<Press<M>>,
    /// The previous press.
    last_click: Option<ClickRecord>,
    /// The payload being carried.
    carry: Option<Carry>,
    /// The element with keyboard focus.
    focused: Option<FocusId>,
    /// An element asked to be focused once it appears.
    focus_request: Option<(FocusId, u8)>,
    /// The focus ids painted by the previous frame.
    known_focus: Vec<FocusId>,
    /// The tooltip timer.
    tooltip: Option<TooltipTimer>,
    /// Whether the tooltip is suppressed until the pointer moves.
    tooltip_hidden: bool,
    /// The areas drawn over the window.
    overlay_rects: Vec<Rect>,
    /// The earliest time a frame is wanted without an event.
    wake: Option<Duration>,
    /// Whether anything happened since the last frame.
    dirty: bool,
    /// Whether the last event was used by the interface.
    consumed: bool,
    /// The cursor to show.
    cursor: CursorShape,
    /// Messages produced while a frame was painted, not yet taken.
    pending: Vec<M>,
}

impl<M: Clone + 'static> Gui<M> {
    /// A driver painting in a theme.
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            text: TextSystem::new(),
            list: DrawList::new(Size::ZERO, 1.0),
            output: DrawOutput::default(),
            sink: FrameSink::default(),
            shortcuts: Vec::new(),
            clipboard: Clipboard::memory(),
            now: Duration::ZERO,
            viewport: Size::ZERO,
            scale: 1.0,
            pointer: None,
            modifiers: Modifiers::default(),
            hover: None,
            hover_chain: Vec::new(),
            hover_handlers: Vec::new(),
            press: None,
            last_click: None,
            carry: None,
            focused: None,
            focus_request: None,
            known_focus: Vec::new(),
            tooltip: None,
            tooltip_hidden: false,
            overlay_rects: Vec::new(),
            wake: None,
            dirty: true,
            consumed: false,
            cursor: CursorShape::Arrow,
            pending: Vec::new(),
        }
    }

    /// The theme frames are painted from.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Paints later frames in a theme.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        self.dirty = true;
    }

    /// The text system, for measuring text outside a frame.
    pub fn text(&mut self) -> &mut TextSystem {
        &mut self.text
    }

    /// Uses the system clipboard through callbacks.
    pub fn set_clipboard(&mut self, clipboard: Clipboard) {
        self.clipboard = clipboard;
    }

    /// The clipboard.
    pub fn clipboard(&self) -> &Clipboard {
        &self.clipboard
    }

    /// Replaces the shortcuts.
    pub fn set_shortcuts(&mut self, shortcuts: Vec<Shortcut<M>>) {
        self.shortcuts = shortcuts;
    }

    /// Decodes colours to linear light, for a target that encodes sRGB on write.
    pub fn set_linear_output(&mut self, linear: bool) {
        self.list.set_linear_output(linear);
    }

    /// Sets the time of the next events and frame, since the program started.
    pub fn set_time(&mut self, now: Duration) {
        self.now = now;
    }

    /// The window in logical pixels, as of the last frame.
    pub fn viewport(&self) -> Size {
        self.viewport
    }

    /// The last finished frame.
    pub fn draw_output(&self) -> &DrawOutput {
        &self.output
    }

    /// The atlas pixels, when they changed since the last call.
    pub fn take_atlas_update(&mut self) -> Option<AtlasUpdate<'_>> {
        if !self.text.atlas_mut().take_dirty() {
            return None;
        }
        let atlas = self.text.atlas();
        Some(AtlasUpdate {
            extent: atlas.extent(),
            pixels: atlas.pixels(),
        })
    }

    /// Whether the keyboard goes to a text sink, so the application must not
    /// treat typed keys as commands.
    pub fn wants_keyboard(&self) -> bool {
        self.focused_region()
            .is_some_and(|index| self.sink.regions[index].behavior.text.is_some())
    }

    /// Whether the pointer is over the interface, or the interface holds it, so
    /// the application must not give it to the view underneath.
    pub fn wants_pointer(&self) -> bool {
        self.press.is_some()
            || self.carry.is_some()
            || self
                .pointer
                .is_some_and(|point| self.topmost(point).is_some())
    }

    /// The cursor shape the interface asks for.
    pub fn cursor(&self) -> CursorShape {
        self.cursor
    }

    /// The areas drawn over the window by popups, tooltips and the drag ghost,
    /// for cutting holes in a window embedded underneath.
    pub fn overlay_rects(&self) -> &[Rect] {
        &self.overlay_rects
    }

    /// Where the input method window belongs, when a text sink has focus.
    pub fn text_input_area(&self) -> Option<Rect> {
        let index = self.focused_region()?;
        self.sink.regions[index].behavior.ime_area
    }

    /// The element with keyboard focus.
    pub fn focused(&self) -> Option<FocusId> {
        self.focused
    }

    /// Gives keyboard focus to an element, now if it exists and when it
    /// appears if it does not.
    pub fn focus(&mut self, id: FocusId) {
        self.set_focus(Some(id), &mut Vec::new());
        self.focus_request = Some((id, FOCUS_REQUEST_FRAMES));
        self.dirty = true;
    }

    /// Takes keyboard focus away.
    pub fn blur(&mut self) {
        self.set_focus(None, &mut Vec::new());
        self.focus_request = None;
        self.dirty = true;
    }

    /// Whether a frame is wanted: something happened since the last one.
    pub fn needs_redraw(&self) -> bool {
        self.dirty
    }

    /// The time the next frame is wanted at without any event, for a tooltip
    /// about to show or a caret about to blink.
    pub fn next_wake(&self) -> Option<Duration> {
        let tooltip = self.tooltip_deadline();
        match (self.wake, tooltip) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Takes the messages that painting a frame produced: hover and focus
    /// changes that followed from the new layout, such as an element taking
    /// focus when it appears. [`Gui::event`] returns them first when they are
    /// not taken.
    pub fn take_pending(&mut self) -> Vec<M> {
        std::mem::take(&mut self.pending)
    }

    /// Whether the last event was used by the interface.
    pub fn last_event_consumed(&self) -> bool {
        self.consumed
    }

    /// The payload being carried if it is a `P`.
    pub fn carried<P: 'static>(&self) -> Option<&P> {
        self.carry
            .as_ref()
            .and_then(|carry| carry.payload.downcast_ref::<P>())
    }

    /// Abandons the drag in progress without sending a drop.
    pub fn cancel_drag(&mut self) -> Vec<M> {
        let mut messages = Vec::new();
        self.cancel_gestures(&mut messages);
        messages
    }

    /// Keeps the text of what later frames draw, for [`Gui::text_runs`].
    pub fn record_text(&mut self, recording: bool) {
        self.list.record_text(recording);
    }

    /// The text and line box of each run the last frame drew, when recording.
    pub fn text_runs(&self) -> &[(String, Rect)] {
        self.list.text_runs()
    }

    /// The index of the topmost region at a point.
    pub fn hit_test(&self, point: Point) -> Option<usize> {
        self.topmost(point)
    }

    /// The layer popups that block the pointer start at: regions below it
    /// cannot be reached.
    fn modal_floor(&self) -> u32 {
        self.sink
            .popups
            .iter()
            .filter(|popup| popup.modal)
            .map(|popup| popup.layer)
            .max()
            .unwrap_or(0)
    }

    /// The topmost region containing a point, later layers and later paints
    /// winning.
    fn topmost(&self, point: Point) -> Option<usize> {
        let floor = self.modal_floor();
        let mut best: Option<usize> = None;
        for (index, region) in self.sink.regions.iter().enumerate() {
            if region.layer < floor || !region.bounds.contains(point) {
                continue;
            }
            let better = match best {
                None => true,
                Some(found) => region.layer >= self.sink.regions[found].layer,
            };
            if better {
                best = Some(index);
            }
        }
        best
    }

    /// A region and its ancestors, innermost first.
    fn ancestors(&self, index: Option<usize>) -> Vec<usize> {
        let mut chain = Vec::new();
        let mut next = index;
        while let Some(current) = next {
            if current >= self.sink.regions.len() || chain.contains(&current) {
                break;
            }
            chain.push(current);
            next = self.sink.regions[current].parent;
        }
        chain
    }

    /// The region holding keyboard focus.
    fn focused_region(&self) -> Option<usize> {
        let id = self.focused?;
        self.sink
            .regions
            .iter()
            .rposition(|region| region.behavior.focus == Some(id))
    }

    /// The regions that can take focus, in paint order, reachable through any
    /// modal popup.
    fn focus_order(&self) -> Vec<usize> {
        let floor = self.modal_floor();
        self.sink
            .regions
            .iter()
            .enumerate()
            .filter(|(_, region)| {
                region.behavior.focus.is_some()
                    && region.layer >= floor
                    && !region.bounds.is_empty()
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// Moves keyboard focus, telling the elements that lost and gained it.
    fn set_focus(&mut self, id: Option<FocusId>, messages: &mut Vec<M>) {
        if self.focused == id {
            return;
        }
        let old = self
            .focused_region()
            .and_then(|index| self.sink.regions[index].behavior.focus_change.clone());
        self.focused = id;
        if let Some(handler) = old
            && let Some(message) = handler(false)
        {
            messages.push(message);
        }
        let gained = self
            .focused_region()
            .and_then(|index| self.sink.regions[index].behavior.focus_change.clone());
        if let Some(handler) = gained
            && let Some(message) = handler(true)
        {
            messages.push(message);
        }
    }

    /// The region from `start` upwards that can be focused, stopping at an
    /// opaque region.
    fn focus_target(&self, chain: &[usize]) -> Option<FocusId> {
        for index in chain {
            let region = &self.sink.regions[*index];
            if let Some(id) = region.behavior.focus {
                return Some(id);
            }
            if region.behavior.opaque {
                return None;
            }
        }
        None
    }

    /// The first region of a chain that satisfies a test, stopping at an
    /// opaque region that does not.
    fn first_in_chain(
        &self,
        chain: &[usize],
        test: impl Fn(&crate::region::Region<M>) -> bool,
    ) -> Option<usize> {
        for index in chain {
            let region = &self.sink.regions[*index];
            if test(region) {
                return Some(*index);
            }
            if region.behavior.opaque {
                return None;
            }
        }
        None
    }

    /// Recomputes what the pointer is over and tells the elements it entered
    /// and left.
    fn update_hover(&mut self, messages: &mut Vec<M>) {
        let captured = self
            .press
            .as_ref()
            .filter(|press| press.drag_started || press.carrying)
            .map(|press| press.region);
        let target = match captured {
            Some(region) if region < self.sink.regions.len() => Some(region),
            Some(_) => None,
            None => self.pointer.and_then(|point| self.topmost(point)),
        };
        let chain = self.ancestors(target);
        let handlers: Vec<(usize, Handler<bool, M>)> = chain
            .iter()
            .rev()
            .filter_map(|index| {
                self.sink.regions[*index]
                    .behavior
                    .hover
                    .clone()
                    .map(|handler| (*index, handler))
            })
            .collect();
        let old = std::mem::take(&mut self.hover_handlers);
        for (index, handler) in old.iter().rev() {
            if !handlers.iter().any(|(now, _)| now == index)
                && let Some(message) = handler(false)
            {
                messages.push(message);
            }
        }
        for (index, handler) in &handlers {
            if !old.iter().any(|(was, _)| was == index)
                && let Some(message) = handler(true)
            {
                messages.push(message);
            }
        }
        self.hover_handlers = handlers;
        if self.hover != target {
            self.dirty = true;
        }
        self.hover = target;
        self.hover_chain = chain;
        self.update_tooltip();
        self.update_cursor();
    }

    /// Starts, keeps or drops the tooltip timer for what the pointer is over.
    fn update_tooltip(&mut self) {
        let found = self.hover_chain.iter().find_map(|index| {
            self.sink.regions[*index]
                .behavior
                .tooltip
                .clone()
                .map(|text| (*index, text))
        });
        let blocked = self.press.is_some() || self.carry.is_some();
        match found {
            Some((region, text)) if !blocked => {
                let same = self
                    .tooltip
                    .as_ref()
                    .is_some_and(|timer| timer.region == region && timer.text == text);
                if !same {
                    self.tooltip = Some(TooltipTimer {
                        region,
                        text,
                        since: self.now,
                    });
                }
            }
            _ => self.tooltip = None,
        }
    }

    /// Picks the cursor from what the pointer holds or is over.
    fn update_cursor(&mut self) {
        if let Some(carry) = &self.carry {
            self.cursor = if carry.target.is_some() {
                CursorShape::Hand
            } else {
                CursorShape::Arrow
            };
            return;
        }
        let chain = if let Some(press) = self.press.as_ref().filter(|press| press.drag_started) {
            self.ancestors(Some(press.region))
        } else {
            self.hover_chain.clone()
        };
        self.cursor = chain
            .iter()
            .find_map(|index| self.sink.regions[*index].behavior.cursor)
            .unwrap_or(CursorShape::Arrow);
    }

    /// When the tooltip under the pointer is due, if it has not shown.
    fn tooltip_deadline(&self) -> Option<Duration> {
        let timer = self.tooltip.as_ref()?;
        if self.tooltip_hidden {
            return None;
        }
        let due = timer.since + Duration::from_millis(self.theme.metrics.tooltip_delay_ms);
        (self.now < due).then_some(due)
    }

    /// The tooltip to show now.
    fn visible_tooltip(&self) -> Option<&TooltipTimer> {
        let timer = self.tooltip.as_ref()?;
        let due = timer.since + Duration::from_millis(self.theme.metrics.tooltip_delay_ms);
        (!self.tooltip_hidden && self.now >= due).then_some(timer)
    }

    /// Cancels the press and the carried payload.
    fn cancel_gestures(&mut self, messages: &mut Vec<M>) {
        if let Some(press) = self.press.take()
            && press.drag_started
            && let Some(handler) = press.drag
        {
            let event = DragEvent {
                phase: DragPhase::Cancel,
                start: press.start,
                position: self.pointer.unwrap_or(press.last),
                delta: Point::ZERO,
                modifiers: self.modifiers,
                button: press.button,
            };
            messages.extend(handler(event));
        }
        self.carry = None;
        self.dirty = true;
    }

    /// Routes one window event, returning the messages the interface produced.
    pub fn event(&mut self, event: &Event) -> Vec<M> {
        let mut messages = std::mem::take(&mut self.pending);
        self.consumed = false;
        self.modifiers = event.modifiers;
        match event.kind {
            EventKind::PointerMoved => {
                self.pointer_moved(Point::new(event.x, event.y), &mut messages);
            }
            EventKind::PointerLeft => {
                self.pointer = None;
                self.update_hover(&mut messages);
            }
            EventKind::MouseButton => {
                let position = Point::new(event.x, event.y);
                if event.pressed {
                    self.button_down(event.button, position, &mut messages);
                } else {
                    self.button_up(event.button, position, &mut messages);
                }
            }
            EventKind::MouseWheel => self.wheel(event, &mut messages),
            EventKind::Key => self.key(event, &mut messages),
            EventKind::Text => self.typed(&event.text, &mut messages),
            EventKind::FileDropped => self.file_dropped(event, &mut messages),
            EventKind::FocusLost => {
                self.cancel_gestures(&mut messages);
                self.modifiers = Modifiers::default();
            }
            _ => return messages,
        }
        self.dirty = true;
        messages
    }

    /// Handles the pointer moving.
    fn pointer_moved(&mut self, position: Point, messages: &mut Vec<M>) {
        self.pointer = Some(position);
        self.tooltip_hidden = false;
        self.advance_press(position, messages);
        if let Some(carry) = &self.carry {
            let payload = carry.payload.clone();
            let target = self.drop_target_at(position, payload.as_ref());
            if let Some(carry) = &mut self.carry {
                carry.target = target;
            }
            self.consumed = true;
        }
        self.update_hover(messages);
    }

    /// The region a payload would drop on at a point.
    fn drop_target_at(&self, point: Point, payload: &dyn Any) -> Option<usize> {
        let floor = self.modal_floor();
        self.sink
            .regions
            .iter()
            .enumerate()
            .filter(|(_, region)| region.layer >= floor && region.bounds.contains(point))
            .filter(|(_, region)| {
                region
                    .behavior
                    .drop_target
                    .as_ref()
                    .is_some_and(|target| (target.accepts)(payload))
            })
            .max_by_key(|(index, region)| (region.layer, *index))
            .map(|(index, _)| index)
    }

    /// Moves a held press: starts the drag or the carry once the pointer has
    /// travelled far enough, and sends the drag its moves.
    fn advance_press(&mut self, position: Point, messages: &mut Vec<M>) {
        let threshold = self.theme.metrics.drag_threshold;
        let Some(press) = &mut self.press else {
            return;
        };
        let travelled = position.distance(press.start);
        self.consumed = true;
        let mut events = Vec::new();
        if press.drag.is_some() {
            if !press.drag_started && (press.threshold <= 0.0 || travelled >= press.threshold) {
                press.drag_started = true;
                events.push(DragPhase::Start);
            } else if press.drag_started {
                events.push(DragPhase::Move);
            }
        }
        if press.source.is_some() && !press.carrying && travelled >= threshold {
            press.carrying = true;
            if let Some(source) = press.source.clone() {
                self.carry = Some(Carry {
                    payload: source.payload,
                    ghost: source.ghost,
                    target: None,
                });
            }
        }
        let Some(press) = &mut self.press else {
            return;
        };
        let handler = press.drag.clone();
        let (start, button, modifiers) = (press.start, press.button, self.modifiers);
        let delta = position - press.last;
        press.last = position;
        if let Some(handler) = handler {
            for phase in events {
                let event = DragEvent {
                    phase,
                    start,
                    position,
                    delta,
                    modifiers,
                    button,
                };
                messages.extend(handler(event));
            }
        }
    }

    /// Handles a button going down.
    fn button_down(&mut self, button: MouseButton, position: Point, messages: &mut Vec<M>) {
        self.pointer = Some(position);
        self.tooltip = None;
        if self.dismiss_popup_at(position, messages) {
            self.consumed = true;
            return;
        }
        let hit = self.topmost(position);
        let chain = self.ancestors(hit);
        if button == MouseButton::Left {
            let target = self.focus_target(&chain);
            self.set_focus(target, messages);
            self.focus_request = None;
        }
        self.consumed = hit.is_some();
        let clicks = self.count_click(button, position);
        let pointer_event = PointerEvent {
            position,
            button,
            modifiers: self.modifiers,
            clicks,
        };
        let capture = self.first_in_chain(&chain, |region| {
            let behavior = &region.behavior;
            (behavior.drag.is_some() && behavior.drag_button == button)
                || (button == MouseButton::Left
                    && (behavior.click.is_some() || behavior.drag_source.is_some()))
        });
        self.press = capture.map(|index| {
            let behavior = &self.sink.regions[index].behavior;
            let drags = behavior.drag.is_some() && behavior.drag_button == button;
            Press {
                button,
                start: position,
                last: position,
                region: index,
                drag: if drags { behavior.drag.clone() } else { None },
                threshold: behavior
                    .drag_threshold
                    .unwrap_or(self.theme.metrics.drag_threshold),
                drag_started: false,
                source: if button == MouseButton::Left {
                    behavior.drag_source.clone()
                } else {
                    None
                },
                carrying: false,
                modifiers: self.modifiers,
                clicks,
            }
        });
        let immediate = self
            .press
            .as_ref()
            .is_some_and(|press| press.drag.is_some() && press.threshold <= 0.0);
        if immediate {
            self.advance_press(position, messages);
        }
        if button == MouseButton::Right
            && let Some(index) =
                self.first_in_chain(&chain, |region| region.behavior.secondary_click.is_some())
            && let Some(handler) = self.sink.regions[index].behavior.secondary_click.clone()
        {
            messages.extend(handler(pointer_event));
        }
        if button == MouseButton::Left
            && clicks == 2
            && let Some(index) =
                self.first_in_chain(&chain, |region| region.behavior.double_click.is_some())
            && let Some(handler) = self.sink.regions[index].behavior.double_click.clone()
        {
            messages.extend(handler(pointer_event));
        }
        self.update_hover(messages);
    }

    /// Counts the presses in a row ending with this one.
    fn count_click(&mut self, button: MouseButton, position: Point) -> u32 {
        let count = match self.last_click {
            Some(last)
                if last.button == button
                    && self.now.saturating_sub(last.time) <= DOUBLE_CLICK
                    && last.position.distance(position) <= DOUBLE_CLICK_DISTANCE =>
            {
                last.count + 1
            }
            _ => 1,
        };
        self.last_click = Some(ClickRecord {
            time: self.now,
            position,
            button,
            count,
        });
        count
    }

    /// Dismisses the topmost dismissable popup if a press at a point is
    /// outside it and the popups above it; true when the press is used up.
    fn dismiss_popup_at(&mut self, position: Point, messages: &mut Vec<M>) -> bool {
        let Some(top) = self
            .sink
            .popups
            .iter()
            .filter(|popup| popup.on_dismiss.is_some())
            .max_by_key(|popup| popup.layer)
        else {
            return false;
        };
        let inside = self
            .sink
            .popups
            .iter()
            .any(|popup| popup.layer >= top.layer && popup.rect.contains(position));
        let ignored = top.ignore.is_some_and(|area| area.contains(position));
        if inside || ignored {
            return false;
        }
        if let Some(handler) = top.on_dismiss.clone() {
            messages.extend(handler());
        }
        true
    }

    /// Handles a button going up.
    fn button_up(&mut self, button: MouseButton, position: Point, messages: &mut Vec<M>) {
        self.pointer = Some(position);
        let Some(press) = self.press.take_if(|press| press.button == button) else {
            return;
        };
        self.consumed = true;
        if press.drag_started
            && let Some(handler) = press.drag.clone()
        {
            let event = DragEvent {
                phase: DragPhase::End,
                start: press.start,
                position,
                delta: position - press.last,
                modifiers: self.modifiers,
                button,
            };
            messages.extend(handler(event));
        }
        if let Some(carry) = self.carry.take() {
            let target = self.drop_target_at(position, carry.payload.as_ref());
            if let Some(index) = target
                && let Some(drop) = self.sink.regions[index].behavior.drop_target.clone()
            {
                messages.extend((drop.on_drop)(carry.payload.as_ref(), position));
            }
        } else if !press.drag_started
            && button == MouseButton::Left
            && press.region < self.sink.regions.len()
        {
            let under = self.ancestors(self.topmost(position));
            if under.contains(&press.region)
                && let Some(handler) = self.sink.regions[press.region].behavior.click.clone()
            {
                messages.extend(handler(PointerEvent {
                    position,
                    button,
                    modifiers: press.modifiers,
                    clicks: press.clicks,
                }));
            }
        }
        self.update_hover(messages);
    }

    /// Routes the wheel to the deepest region under the pointer that takes it.
    fn wheel(&mut self, event: &Event, messages: &mut Vec<M>) {
        let Some(position) = self.pointer else {
            return;
        };
        self.tooltip = None;
        self.tooltip_hidden = true;
        let line = self.theme.metrics.wheel_line;
        let wheel = WheelEvent {
            position,
            delta: Point::new(event.dx * line, event.dy * line),
            modifiers: event.modifiers,
        };
        let floor = self.modal_floor();
        let mut order: Vec<usize> = (0..self.sink.regions.len())
            .filter(|index| {
                let region = &self.sink.regions[*index];
                region.layer >= floor && region.bounds.contains(position)
            })
            .collect();
        order.sort_by_key(|index| (self.sink.regions[*index].layer, *index));
        for index in order.into_iter().rev() {
            let behavior = &self.sink.regions[index].behavior;
            if let Some(handler) = behavior.wheel.clone() {
                match handler(&wheel) {
                    Response::Ignored => {}
                    Response::Consumed => {
                        self.consumed = true;
                        return;
                    }
                    Response::Message(message) => {
                        self.consumed = true;
                        messages.push(message);
                        return;
                    }
                }
            }
            if behavior.opaque {
                self.consumed = true;
                return;
            }
        }
    }

    /// Handles a key.
    fn key(&mut self, event: &Event, messages: &mut Vec<M>) {
        let key = KeyEvent {
            key: event.key,
            character: char::from_u32(event.character).filter(|character| *character != '\0'),
            modifiers: event.modifiers,
            pressed: event.pressed,
            repeat: event.repeat,
        };
        if key.pressed {
            self.tooltip = None;
            self.tooltip_hidden = true;
        }
        let focused = self.focused_region();
        if let Some(index) = focused
            && let Some(handler) = self.sink.regions[index].behavior.key.clone()
        {
            match handler(&key) {
                Response::Ignored => {}
                Response::Consumed => {
                    self.consumed = true;
                    return;
                }
                Response::Message(message) => {
                    self.consumed = true;
                    messages.push(message);
                    return;
                }
            }
        }
        if !key.pressed {
            return;
        }
        if key.key == PhysicalKey::Escape && self.escape(messages) {
            self.consumed = true;
            return;
        }
        let typing = focused.is_some_and(|index| self.sink.regions[index].behavior.text.is_some());
        if let Some(shortcut) = self
            .shortcuts
            .iter()
            .find(|shortcut| shortcut.matches(&key) && !(typing && shortcut.is_plain()))
        {
            messages.push(shortcut.message.clone());
            self.consumed = true;
            return;
        }
        match key.key {
            PhysicalKey::Tab if !key.modifiers.ctrl() && !key.modifiers.alt() => {
                self.traverse_focus(key.modifiers.shift(), messages);
                self.consumed = true;
            }
            PhysicalKey::Enter | PhysicalKey::Space | PhysicalKey::KeypadEnter => {
                self.activate_focused(key.modifiers, messages);
            }
            _ => {}
        }
    }

    /// Handles Escape: cancels a carry or a press, else dismisses the topmost
    /// dismissable popup; true when something was cancelled.
    fn escape(&mut self, messages: &mut Vec<M>) -> bool {
        if self.carry.is_some() || self.press.as_ref().is_some_and(|press| press.drag_started) {
            self.cancel_gestures(messages);
            return true;
        }
        let handler = self
            .sink
            .popups
            .iter()
            .filter(|popup| popup.on_dismiss.is_some())
            .max_by_key(|popup| popup.layer)
            .and_then(|popup| popup.on_dismiss.clone());
        match handler {
            Some(handler) => {
                messages.extend(handler());
                true
            }
            None => false,
        }
    }

    /// Moves keyboard focus to the next or previous focusable region.
    fn traverse_focus(&mut self, backwards: bool, messages: &mut Vec<M>) {
        let order = self.focus_order();
        let ids: Vec<FocusId> = order
            .iter()
            .filter_map(|index| self.sink.regions[*index].behavior.focus)
            .collect();
        if ids.is_empty() {
            return;
        }
        let current = self
            .focused
            .and_then(|id| ids.iter().position(|candidate| *candidate == id));
        let next = match (current, backwards) {
            (Some(index), false) => (index + 1) % ids.len(),
            (Some(index), true) => (index + ids.len() - 1) % ids.len(),
            (None, false) => 0,
            (None, true) => ids.len() - 1,
        };
        self.set_focus(Some(ids[next]), messages);
    }

    /// Clicks the focused region with the keyboard.
    fn activate_focused(&mut self, modifiers: Modifiers, messages: &mut Vec<M>) {
        let Some(index) = self.focused_region() else {
            return;
        };
        let region = &self.sink.regions[index];
        let Some(handler) = region.behavior.click.clone() else {
            return;
        };
        self.consumed = true;
        messages.extend(handler(PointerEvent {
            position: region.full.center(),
            button: MouseButton::Left,
            modifiers,
            clicks: 1,
        }));
    }

    /// Handles typed text.
    fn typed(&mut self, text: &str, messages: &mut Vec<M>) {
        let Some(index) = self.focused_region() else {
            return;
        };
        let Some(handler) = self.sink.regions[index].behavior.text.clone() else {
            return;
        };
        let printable: String = text
            .chars()
            .filter(|character| !character.is_control())
            .collect();
        if printable.is_empty() {
            return;
        }
        match handler(&printable) {
            Response::Ignored => {}
            Response::Consumed => self.consumed = true,
            Response::Message(message) => {
                self.consumed = true;
                messages.push(message);
            }
        }
    }

    /// Handles a file dropped on the window.
    fn file_dropped(&mut self, event: &Event, messages: &mut Vec<M>) {
        let position = Point::new(event.x, event.y);
        let floor = self.modal_floor();
        let found = self
            .sink
            .regions
            .iter()
            .enumerate()
            .filter(|(_, region)| {
                region.layer >= floor
                    && region.bounds.contains(position)
                    && region.behavior.file_drop.is_some()
            })
            .max_by_key(|(index, region)| (region.layer, *index))
            .and_then(|(_, region)| region.behavior.file_drop.clone());
        if let Some(handler) = found {
            self.consumed = true;
            messages.extend(handler(FileDropEvent {
                path: event.text.clone(),
                position,
            }));
        }
    }

    /// The input state painting reads.
    fn input_view(&self) -> InputView {
        InputView {
            pointer: self.pointer,
            hover_chain: self.hover_chain.clone(),
            pressed: self
                .press
                .as_ref()
                .filter(|press| press.button == MouseButton::Left)
                .map(|press| press.region),
            drop_hover: self.carry.as_ref().and_then(|carry| carry.target),
            focused: self.focused,
            now: self.now,
            clipboard: self.clipboard.clone(),
            carried: self.carry.as_ref().map(|carry| carry.payload.clone()),
        }
    }

    /// Rebuilds the tree with `build` and paints it into the draw output.
    ///
    /// `viewport` is the window in logical pixels and `scale` the display scale
    /// factor. The root element is offered the whole window. `build` may run
    /// twice when the glyph atlas grew while painting.
    pub fn frame<E: Element<M>>(
        &mut self,
        viewport: Size,
        scale: f32,
        mut build: impl FnMut(&Theme) -> E,
    ) -> &DrawOutput {
        self.viewport = viewport;
        self.scale = scale;
        self.text.set_scale(scale);
        self.text.begin_frame();
        let previous = std::mem::take(&mut self.sink);
        let mut attempt = 0;
        loop {
            let extent = self.text.atlas().extent();
            self.sink = FrameSink::default();
            self.paint(viewport, scale, &mut build);
            attempt += 1;
            if extent == self.text.atlas().extent() || attempt >= 2 {
                break;
            }
        }
        self.output = self.list.finish();
        self.finish_frame(previous);
        &self.output
    }

    /// Paints one attempt at the frame.
    fn paint<E: Element<M>>(
        &mut self,
        viewport: Size,
        scale: f32,
        build: &mut impl FnMut(&Theme) -> E,
    ) {
        let white = self.text.atlas().white_pixel();
        self.list
            .begin(viewport, scale, [white.position.x, white.position.y]);
        let theme = self.theme.clone();
        let mut root = build(&theme);
        let tooltip = self
            .visible_tooltip()
            .map(|timer| timer.text.clone())
            .zip(self.pointer);
        let ghost = self
            .carry
            .as_ref()
            .map(|carry| carry.ghost.clone())
            .zip(self.pointer);
        let view = self.input_view();
        let mut wake = None;
        {
            let mut cx = PaintContext::new(
                &theme,
                &mut self.text,
                &mut self.list,
                &mut self.sink,
                &view,
            );
            let size = root.measure(viewport, &mut cx.layout());
            root.paint(Rect::new(Point::ZERO, size), &mut cx);
            if let Some((text, at)) = tooltip {
                paint_tooltip(&mut cx, &text, at);
            }
            if let Some((ghost, at)) = ghost {
                paint_ghost(&mut cx, &ghost, at);
            }
            if let Some(due) = cx.sink.wake {
                wake = Some(due);
            }
        }
        self.wake = wake;
    }

    /// Settles what the new frame's regions mean for hover, focus and the
    /// overlays once painting is done.
    fn finish_frame(&mut self, previous: FrameSink<M>) {
        drop(previous);
        self.overlay_rects = self.sink.overlays.clone();
        let present: Vec<FocusId> = self
            .sink
            .regions
            .iter()
            .filter_map(|region| region.behavior.focus)
            .collect();
        let mut messages = Vec::new();
        if let Some((id, frames)) = self.focus_request {
            if present.contains(&id) {
                self.set_focus(Some(id), &mut messages);
                self.focus_request = None;
            } else if frames > 1 {
                self.focus_request = Some((id, frames - 1));
            } else {
                self.focus_request = None;
            }
        }
        let appeared = self
            .sink
            .regions
            .iter()
            .filter(|region| region.behavior.autofocus)
            .filter_map(|region| region.behavior.focus)
            .find(|id| !self.known_focus.contains(id));
        if let Some(id) = appeared {
            self.set_focus(Some(id), &mut messages);
        }
        if let Some(id) = self.focused
            && !present.contains(&id)
            && self
                .focus_request
                .is_none_or(|(requested, _)| requested != id)
        {
            self.focused = None;
        }
        self.known_focus = present;
        let before = self.hover_chain.clone();
        self.update_hover(&mut messages);
        self.dirty = before != self.hover_chain;
        self.pending.extend(messages);
    }
}

/// Paints a tooltip over the window next to a point.
fn paint_tooltip<M>(cx: &mut PaintContext<'_, M>, text: &str, at: Point) {
    let style = cx.theme.body();
    let ranges = cx.text.wrap(text, style, TOOLTIP_WIDTH);
    let lines: Vec<String> = ranges
        .into_iter()
        .map(|range| text[range].to_owned())
        .collect();
    let widest = lines
        .iter()
        .map(|line| cx.measure_text(line, style).width)
        .fold(0.0, f32::max);
    let padding = cx.theme.metrics.frame_padding;
    let size = Size::new(
        widest + padding.horizontal(),
        lines.len() as f32 * style.line_height + padding.vertical(),
    );
    let window = cx.viewport();
    let rect = place(
        Placement::At(Point::new(at.x + TOOLTIP_OFFSET.x, at.y + TOOLTIP_OFFSET.y)),
        size,
        window,
    );
    let palette = cx.theme.palette;
    let radius = cx.theme.metrics.radius;
    cx.with_layer(|cx| {
        cx.rect(
            rect,
            &RectStyle::filled(palette.panel_background)
                .rounded(radius)
                .bordered(1.0, palette.border),
        );
        for (row, line) in lines.iter().enumerate() {
            let origin = Point::new(
                rect.left() + padding.left,
                rect.top() + padding.top + row as f32 * style.line_height,
            );
            cx.draw_text(origin, line, style, palette.text);
        }
    });
    cx.add_overlay_rect(rect);
}

/// Paints the ghost of a carried payload beside the pointer.
fn paint_ghost<M>(cx: &mut PaintContext<'_, M>, ghost: &Ghost, at: Point) {
    let style = cx.theme.body();
    let icon_style = FontStyle::new(FontFamily::Icon, style.size + 1.0);
    let padding = cx.theme.metrics.frame_padding;
    let icon_width = ghost.icon.map_or(0.0, |icon| {
        cx.measure_text(&icon.to_string(), icon_style).width + 6.0
    });
    let label_width = cx.measure_text(&ghost.label, style).width;
    let size = Size::new(
        icon_width + label_width + padding.horizontal(),
        style.line_height + padding.vertical(),
    );
    let window = cx.viewport();
    let rect = place(
        Placement::At(Point::new(at.x + GHOST_OFFSET.x, at.y + GHOST_OFFSET.y)),
        size,
        window,
    );
    let palette = cx.theme.palette;
    let accent = cx.theme.accent;
    let radius = cx.theme.metrics.radius;
    cx.with_layer(|cx| {
        cx.rect(
            rect,
            &RectStyle::filled(palette.input_active.alpha(0.92))
                .rounded(radius)
                .bordered(1.0, accent),
        );
        let mut x = rect.left() + padding.left;
        let y = rect.top() + padding.top;
        if let Some(icon) = ghost.icon {
            cx.draw_text(
                Point::new(x, y),
                &icon.to_string(),
                icon_style,
                palette.text_secondary,
            );
            x += icon_width;
        }
        cx.draw_text(Point::new(x, y), &ghost.label, style, palette.text);
    });
    cx.add_overlay_rect(rect);
}
