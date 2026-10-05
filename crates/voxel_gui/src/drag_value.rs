//! Drag values: numbers changed by dragging sideways or by typing, the
//! replacement of `DragFloat` and `DragInt`.
//!
//! Dragging a value box changes it by `speed` per pixel (Shift is ten times
//! faster, Alt ten times slower) within an optional range. A double click or a
//! control click turns the box into a text field: Enter commits, Escape or
//! losing focus without a change leaves the value alone.
//!
//! A widget reports what the user does as [`Gesture`]s so the application can
//! fold one drag or one typed value into a single undo entry, the way the C++
//! editor's `EditTracker` did: [`Gesture::Started`] when a drag begins,
//! [`Gesture::Changed`] for every new value, [`Gesture::Ended`] when it
//! finishes. A `Changed` outside a `Started` and an `Ended` is a complete edit
//! of its own, which is what a typed value is.

use std::rc::Rc;

use crate::behavior::{Behavior, Interactive};
use crate::color::Rgba;
use crate::div::{Div, h_flex};
use crate::element::{Element, LayoutContext, PaintContext};
use crate::field::{FieldHandle, field, field_state};
use crate::geometry::{Rect, Size};
use crate::input::{CursorShape, DragEvent, DragPhase, FocusId, ModifiersExt, PointerEvent};
use crate::number_format::NumberFormat;
use crate::paint_kit::{draw_text_at, draw_text_centered, paint_frame};
use crate::patch::{Patched, patched};
use crate::states::Shared;
use crate::style::{Length, Style, Styled};
use crate::theme::Theme;

/// How much faster a drag goes with Shift held.
const FAST: f64 = 10.0;
/// How much slower a drag goes with Alt held.
const SLOW: f64 = 0.1;
/// How far the pointer moves before a press on a value is a drag.
const DRAG_START: f32 = 2.0;

/// One step of the user changing a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture<T> {
    /// A drag began; later changes belong to one edit.
    Started,
    /// The value is now this.
    Changed(T),
    /// The edit finished. `committed` is false when nothing changed or the
    /// edit was abandoned, in which case the application restores the value it
    /// had when the gesture started.
    Ended {
        /// Whether the edit stands.
        committed: bool,
    },
}

/// The values a widget may take; either end may be open.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ValueRange {
    /// The smallest value.
    pub min: Option<f64>,
    /// The largest value.
    pub max: Option<f64>,
}

impl ValueRange {
    /// Any value.
    pub const NONE: Self = Self {
        min: None,
        max: None,
    };

    /// Values from `low` to `high`.
    pub const fn between(low: f64, high: f64) -> Self {
        Self {
            min: Some(low),
            max: Some(high),
        }
    }

    /// Values from `low` to `high`, or any value when `low` is not below
    /// `high`.
    pub fn optional(low: f64, high: f64) -> Self {
        if low < high {
            Self::between(low, high)
        } else {
            Self::NONE
        }
    }

    /// A value held inside the range.
    pub fn clamp(self, value: f64) -> f64 {
        let capped = self.max.map_or(value, |max| value.min(max));
        self.min.map_or(capped, |min| capped.max(min))
    }
}

/// What a drag value keeps between frames.
#[derive(Debug)]
pub struct DragState {
    /// Whether the box is a text field.
    typing: bool,
    /// The text being typed.
    field: FieldHandle,
    /// The value the drag has accumulated, before rounding.
    accum: f64,
    /// The last value sent.
    last: f64,
    /// Whether the drag changed the value.
    changed: bool,
}

impl Default for DragState {
    /// A box that is not being edited.
    fn default() -> Self {
        Self {
            typing: false,
            field: field_state("", false),
            accum: 0.0,
            last: 0.0,
            changed: false,
        }
    }
}

impl DragState {
    /// Whether the box is a text field.
    pub fn is_typing(&self) -> bool {
        self.typing
    }

    /// Turns the box into a text field holding `text`, all selected.
    pub fn begin_typing(&mut self, text: &str) {
        self.typing = true;
        let mut field = self.field.borrow_mut();
        field.edit.set_text(text);
        field.edit.select_all();
        field.modified = false;
    }

    /// Turns the text field back into a box.
    pub fn stop_typing(&mut self) {
        self.typing = false;
    }

    /// Starts a drag from `value`.
    pub(crate) fn begin_gesture(&mut self, value: f64) {
        self.accum = value;
        self.last = value;
        self.changed = false;
    }

    /// Records that the drag reached `next`; returns it when it is new.
    pub(crate) fn step_to(&mut self, next: f64) -> Option<f64> {
        if next == self.last {
            return None;
        }
        self.last = next;
        self.changed = true;
        Some(next)
    }

    /// Whether the drag in progress changed the value.
    pub(crate) fn gesture_changed(&self) -> bool {
        self.changed
    }
}

/// The state of one drag value or slider, shared with the caller.
pub type DragHandle = Shared<DragState>;

/// A fresh state.
pub fn drag_state() -> DragHandle {
    DragHandle::default()
}

/// What a drag value sends.
pub(crate) type Emit<M> = Rc<dyn Fn(Gesture<f64>) -> M>;

/// Everything the text field of a value needs.
pub(crate) struct Typing<M> {
    /// The field's name.
    pub id: FocusId,
    /// The state holding the text.
    pub state: DragHandle,
    /// How the value reads.
    pub format: NumberFormat,
    /// The values allowed.
    pub range: ValueRange,
    /// The value now.
    pub current: f64,
    /// What the field sends.
    pub emit: Emit<M>,
}

/// The text field that replaces a value box while it is typed into.
pub(crate) fn typing_field<M: 'static>(typing: Typing<M>) -> Patched<M> {
    let Typing {
        id,
        state,
        format,
        range,
        current,
        emit,
    } = typing;
    let field_handle = state.borrow().field.clone();
    let commit_state = state.clone();
    let commit_emit = emit.clone();
    let commit_format = format;
    let cancel_state = state.clone();
    let cancel_emit = emit;
    let element = field::<M>(id, field_handle)
        .autofocus()
        .on_commit(move |text| {
            commit_state.borrow_mut().stop_typing();
            let parsed = commit_format
                .parse_text(text)
                .map(|value| commit_format.round(range.clamp(value)));
            match parsed {
                Some(value) if value != commit_format.round(current) => {
                    commit_emit(Gesture::Changed(value))
                }
                _ => commit_emit(Gesture::Ended { committed: false }),
            }
        })
        .on_cancel(move || {
            cancel_state.borrow_mut().stop_typing();
            cancel_emit(Gesture::Ended { committed: false })
        });
    patched(element, move |behavior: &mut Behavior<M>| {
        let previous = behavior.focus_change.take();
        behavior.focus_change = Some(Rc::new(move |gained| {
            let message = previous.as_ref().and_then(|handler| handler(gained));
            if !gained {
                state.borrow_mut().stop_typing();
            }
            message
        }));
    })
}

/// A number changed by dragging sideways or by typing.
pub struct DragValue<M> {
    /// The name of the text field the box turns into.
    id: FocusId,
    /// The state kept between frames.
    state: DragHandle,
    /// The value now.
    value: f64,
    /// How much the value changes per pixel dragged.
    speed: f64,
    /// The values allowed.
    range: ValueRange,
    /// How the value reads.
    format: NumberFormat,
    /// The colour of the border and the label.
    tint: Option<Rgba>,
    /// A short label at the left of the box.
    label: Option<String>,
    /// What the widget sends.
    emit: Option<Emit<M>>,
    /// Whether the box refuses input.
    disabled: bool,
    /// How the box is sized in its parent.
    style: Style,
    /// The behaviour the caller added, such as a tooltip.
    behavior: Behavior<M>,
}

/// A drag value showing `value`, its text field named `id`.
pub fn drag_value<M>(id: FocusId, state: DragHandle, value: f64) -> DragValue<M> {
    DragValue {
        id,
        state,
        value,
        speed: 0.01,
        range: ValueRange::NONE,
        format: NumberFormat::decimals(3),
        tint: None,
        label: None,
        emit: None,
        disabled: false,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
        behavior: Behavior::default(),
    }
}

impl<M> DragValue<M> {
    /// Changes the value by `speed` per pixel dragged.
    pub fn speed(mut self, speed: f64) -> Self {
        self.speed = speed;
        self
    }

    /// Holds the value inside a range.
    pub fn range(mut self, range: ValueRange) -> Self {
        self.range = range;
        self
    }

    /// Shows the value in a format.
    pub fn format(mut self, format: NumberFormat) -> Self {
        self.format = format;
        self
    }

    /// Shows whole numbers.
    pub fn integer(self) -> Self {
        self.format(NumberFormat::integer())
    }

    /// Outlines the box and colours its label.
    pub fn tint(mut self, color: Rgba) -> Self {
        self.tint = Some(color);
        self
    }

    /// Puts a short label at the left of the box.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Refuses input and draws the box dim.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Sends what `build` makes of every step of an edit.
    pub fn on_gesture(mut self, build: impl Fn(Gesture<f64>) -> M + 'static) -> Self {
        self.emit = Some(Rc::new(build));
        self
    }

    /// A value rounded to the format and held in range.
    fn settle(&self, value: f64) -> f64 {
        self.format.round(self.range.clamp(value))
    }
}

impl<M> Styled for DragValue<M> {
    /// How the box is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Interactive<M> for DragValue<M> {
    /// The behaviour the caller adds to the box.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

/// The speed multiplier of the modifiers held.
fn speed_factor(modifiers: crate::input::Modifiers) -> f64 {
    if modifiers.shift() {
        FAST
    } else if modifiers.alt() {
        SLOW
    } else {
        1.0
    }
}

/// What a drag does to a value, apart from the widget it is painted as.
struct DragCore {
    /// The state.
    state: DragHandle,
    /// The value when the frame was built.
    value: f64,
    /// The change per pixel.
    speed: f64,
    /// The values allowed.
    range: ValueRange,
    /// How the value reads.
    format: NumberFormat,
}

impl DragCore {
    /// The gesture a step of a drag makes, if any.
    fn drag(&self, event: DragEvent) -> Option<Gesture<f64>> {
        let mut state = self.state.borrow_mut();
        match event.phase {
            DragPhase::Start => {
                state.begin_gesture(self.value);
                Some(Gesture::Started)
            }
            DragPhase::Move => {
                let step = f64::from(event.delta.x) * self.speed * speed_factor(event.modifiers);
                state.accum = self.range.clamp(state.accum + step);
                let next = self.format.round(state.accum);
                state.step_to(next).map(Gesture::Changed)
            }
            DragPhase::End => Some(Gesture::Ended {
                committed: state.gesture_changed(),
            }),
            DragPhase::Cancel => Some(Gesture::Ended { committed: false }),
        }
    }

    /// Turns the box into a text field showing the value.
    fn begin_typing(&self) {
        self.state
            .borrow_mut()
            .begin_typing(&self.format.plain(self.value));
    }
}

impl<M: 'static> DragValue<M> {
    /// The behaviour of the box: drag, click and double click.
    fn make_behavior(&mut self) -> Behavior<M> {
        let mut behavior = std::mem::take(&mut self.behavior);
        behavior.cursor = Some(CursorShape::ResizeHorizontal);
        let (Some(emit), false) = (self.emit.clone(), self.disabled) else {
            return behavior;
        };
        let core = Rc::new(DragCore {
            state: self.state.clone(),
            value: self.value,
            speed: self.speed,
            range: self.range,
            format: self.format.clone(),
        });
        let drag_core = core.clone();
        behavior.drag = Some(Rc::new(move |event| {
            drag_core.drag(event).map(|gesture| emit(gesture))
        }));
        behavior.drag_threshold = Some(DRAG_START);
        let click_core = core.clone();
        behavior.click = Some(Rc::new(move |event: PointerEvent| {
            if event.modifiers.ctrl() {
                click_core.begin_typing();
            }
            None
        }));
        behavior.double_click = Some(Rc::new(move |_| {
            core.begin_typing();
            None
        }));
        behavior
    }
}

impl<M: 'static> Element<M> for DragValue<M> {
    /// The box's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// A line of text in a frame, as wide as the room offered.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => 80.0,
        };
        Size::new(width, cx.theme.control_height())
    }

    /// Paints the frame, label and value, or the text field while it is typed
    /// into.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let typing = self.state.borrow().is_typing();
        if let (true, Some(emit)) = (typing, self.emit.clone()) {
            let mut element = typing_field(Typing {
                id: self.id,
                state: self.state.clone(),
                format: self.format.clone(),
                range: self.range,
                current: self.value,
                emit,
            });
            element.paint(bounds, cx);
            return;
        }
        let behavior = self.make_behavior();
        let interaction = cx.region(bounds, behavior);
        let theme = cx.theme;
        let palette = theme.palette;
        let font = theme.body();
        let dim = if self.disabled { 0.5 } else { 1.0 };
        let dragging = interaction.pressed && !self.disabled;
        paint_frame(
            cx,
            bounds,
            crate::element::Interaction {
                pressed: dragging,
                ..interaction
            },
            self.tint.map(|tint| tint.alpha(0.7 * dim)),
        );
        let pad = theme.metrics.frame_padding;
        let inner = bounds.inset_by(pad);
        let mut left = inner.left();
        if let Some(label) = &self.label {
            let color = self.tint.unwrap_or(palette.text_secondary);
            let width = draw_text_at(cx, left, bounds, label, font, color.alpha(dim));
            left += width + 4.0;
        }
        let text_area = Rect::new(
            crate::geometry::Point::new(left, bounds.top()),
            Size::new((inner.right() - left).max(0.0), bounds.height()),
        );
        let shown = self.format.format(self.settle(self.value));
        draw_text_centered(cx, text_area, &shown, font, palette.text.alpha(dim));
    }
}

/// What a vector of drag values sends, given the axis.
type EmitAxis<M> = Rc<dyn Fn(usize, Gesture<f64>) -> M>;

/// Three axis-coloured drag values in a row.
pub struct VectorDrag<M> {
    /// The names of the three boxes, one per axis.
    id: FocusId,
    /// The states of the three boxes.
    states: [DragHandle; 3],
    /// The three values.
    values: [f64; 3],
    /// The change per pixel.
    speed: f64,
    /// The values allowed.
    range: ValueRange,
    /// How the values read.
    format: NumberFormat,
    /// The labels of the boxes.
    labels: [&'static str; 3],
    /// What the widget sends, given the axis.
    emit: Option<EmitAxis<M>>,
    /// Whether the boxes refuse input.
    disabled: bool,
    /// How the row is sized in its parent.
    style: Style,
    /// The row, built on first use.
    div: Option<Div<M>>,
}

/// Three drag values for the components of a vector; their text fields are
/// named by indexing `id` with the axis.
pub fn vector_drag<M>(id: FocusId, states: [DragHandle; 3], values: [f64; 3]) -> VectorDrag<M> {
    VectorDrag {
        id,
        states,
        values,
        speed: 0.01,
        range: ValueRange::NONE,
        format: NumberFormat::decimals(3),
        labels: ["X", "Y", "Z"],
        emit: None,
        disabled: false,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
        div: None,
    }
}

impl<M> VectorDrag<M> {
    /// Changes a component by `speed` per pixel dragged.
    pub fn speed(mut self, speed: f64) -> Self {
        self.speed = speed;
        self
    }

    /// Holds every component inside a range.
    pub fn range(mut self, range: ValueRange) -> Self {
        self.range = range;
        self
    }

    /// Shows the components in a format.
    pub fn format(mut self, format: NumberFormat) -> Self {
        self.format = format;
        self
    }

    /// Replaces the labels `X`, `Y` and `Z`.
    pub fn labels(mut self, labels: [&'static str; 3]) -> Self {
        self.labels = labels;
        self
    }

    /// Refuses input and draws the boxes dim.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Sends what `build` makes of a step of an edit of component `axis`.
    pub fn on_gesture(mut self, build: impl Fn(usize, Gesture<f64>) -> M + 'static) -> Self {
        self.emit = Some(Rc::new(build));
        self
    }
}

impl<M: 'static> VectorDrag<M> {
    /// Builds the row for a theme.
    fn build(&mut self, theme: &Theme) {
        if self.div.is_some() {
            return;
        }
        let palette = theme.palette;
        let tints = [palette.axis_x, palette.axis_y, palette.axis_z];
        let mut row = h_flex::<M>().gap(4.0);
        for (axis, tint) in tints.into_iter().enumerate() {
            let mut value = drag_value::<M>(
                self.id.indexed(axis as u64),
                self.states[axis].clone(),
                self.values[axis],
            )
            .speed(self.speed)
            .range(self.range)
            .format(self.format.clone())
            .tint(tint)
            .label(self.labels[axis])
            .disabled(self.disabled);
            if let Some(emit) = self.emit.clone() {
                value = value.on_gesture(move |gesture| emit(axis, gesture));
            }
            row = row.child(value);
        }
        self.div = Some(row);
    }
}

impl<M> Styled for VectorDrag<M> {
    /// How the row is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M: 'static> Element<M> for VectorDrag<M> {
    /// The row's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The row's size.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        self.build(cx.theme);
        match &mut self.div {
            Some(div) => div.measure(available, cx),
            None => Size::ZERO,
        }
    }

    /// Paints the three boxes.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.build(cx.theme);
        if let Some(div) = &mut self.div {
            div.paint(bounds, cx);
        }
    }
}
