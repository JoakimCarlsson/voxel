//! The slider: a number inside a range chosen by a position along a track, the
//! replacement of `SliderFloat`.
//!
//! The value follows the pointer while the track is dragged and jumps to it on
//! a click. Double click or control click types a value, as for a
//! [`DragValue`](crate::DragValue), and the steps are reported as the same
//! [`Gesture`]s.

use std::rc::Rc;

use crate::behavior::{Behavior, Interactive};
use crate::drag_value::{DragHandle, Emit, Gesture, Typing, ValueRange, typing_field};
use crate::draw::RectStyle;
use crate::element::{Element, Interaction, LayoutContext, PaintContext};
use crate::geometry::{Rect, Size};
use crate::input::{CursorShape, DragEvent, DragPhase, FocusId, ModifiersExt, PointerEvent};
use crate::number_format::NumberFormat;
use crate::paint_kit::{draw_text_centered, paint_frame};
use crate::style::{Length, Style, Styled};

/// The width of the grab handle in logical pixels.
const GRAB_WIDTH: f32 = 6.0;
/// How far the pointer moves before a press on the track is a drag.
const DRAG_START: f32 = 0.5;

/// A number inside a range, chosen along a track.
pub struct Slider<M> {
    /// The name of the text field the track turns into.
    id: FocusId,
    /// The state kept between frames.
    state: DragHandle,
    /// The value now.
    value: f64,
    /// The first end of the track.
    low: f64,
    /// The other end of the track.
    high: f64,
    /// How the value reads.
    format: NumberFormat,
    /// What the slider sends.
    emit: Option<Emit<M>>,
    /// Whether the slider refuses input.
    disabled: bool,
    /// How the slider is sized in its parent.
    style: Style,
    /// The behaviour the caller added.
    behavior: Behavior<M>,
}

/// A slider showing `value` between `low` and `high`.
pub fn slider<M>(id: FocusId, state: DragHandle, value: f64, low: f64, high: f64) -> Slider<M> {
    Slider {
        id,
        state,
        value,
        low,
        high,
        format: NumberFormat::decimals(3),
        emit: None,
        disabled: false,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
        behavior: Behavior::default(),
    }
}

impl<M> Slider<M> {
    /// Shows the value in a format.
    pub fn format(mut self, format: NumberFormat) -> Self {
        self.format = format;
        self
    }

    /// Refuses input and draws the slider dim.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Sends what `build` makes of every step of an edit.
    pub fn on_gesture(mut self, build: impl Fn(Gesture<f64>) -> M + 'static) -> Self {
        self.emit = Some(Rc::new(build));
        self
    }

    /// The range the value may take.
    fn range(&self) -> ValueRange {
        ValueRange::between(self.low.min(self.high), self.low.max(self.high))
    }

    /// The fraction of the track a value is at.
    fn fraction(&self) -> f32 {
        if self.high == self.low {
            return 0.0;
        }
        (((self.value - self.low) / (self.high - self.low)).clamp(0.0, 1.0)) as f32
    }
}

impl<M> Styled for Slider<M> {
    /// How the slider is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Interactive<M> for Slider<M> {
    /// The behaviour the caller adds to the slider.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

/// What dragging a track does to a value.
struct SliderCore {
    /// The state.
    state: DragHandle,
    /// The value when the frame was built.
    value: f64,
    /// The track.
    track: Rect,
    /// The first end.
    low: f64,
    /// The other end.
    high: f64,
    /// How the value reads.
    format: NumberFormat,
}

impl SliderCore {
    /// The value at a horizontal position on the track.
    fn value_at(&self, x: f32) -> f64 {
        let span = (self.track.width() - GRAB_WIDTH).max(1.0);
        let fraction =
            f64::from(((x - self.track.left() - GRAB_WIDTH * 0.5) / span).clamp(0.0, 1.0));
        self.format
            .round(self.low + (self.high - self.low) * fraction)
    }

    /// The gesture a step of a drag makes, if any.
    fn drag(&self, event: DragEvent) -> Option<Gesture<f64>> {
        let mut state = self.state.borrow_mut();
        match event.phase {
            DragPhase::Start => {
                state.begin_gesture(self.value);
                Some(Gesture::Started)
            }
            DragPhase::Move => {
                let next = self.value_at(event.position.x);
                state.step_to(next).map(Gesture::Changed)
            }
            DragPhase::End => Some(Gesture::Ended {
                committed: state.gesture_changed(),
            }),
            DragPhase::Cancel => Some(Gesture::Ended { committed: false }),
        }
    }

    /// Turns the track into a text field showing the value.
    fn begin_typing(&self) {
        self.state
            .borrow_mut()
            .begin_typing(&self.format.plain(self.value));
    }
}

impl<M: 'static> Slider<M> {
    /// The behaviour of the track.
    fn make_behavior(&mut self, track: Rect) -> Behavior<M> {
        let mut behavior = std::mem::take(&mut self.behavior);
        behavior.cursor = Some(CursorShape::Arrow);
        let (Some(emit), false) = (self.emit.clone(), self.disabled) else {
            return behavior;
        };
        let core = Rc::new(SliderCore {
            state: self.state.clone(),
            value: self.value,
            track,
            low: self.low,
            high: self.high,
            format: self.format.clone(),
        });
        let drag_core = core.clone();
        let drag_emit = emit.clone();
        behavior.drag = Some(Rc::new(move |event| {
            drag_core.drag(event).map(|gesture| drag_emit(gesture))
        }));
        behavior.drag_threshold = Some(DRAG_START);
        let click_core = core.clone();
        behavior.click = Some(Rc::new(move |event: PointerEvent| {
            if event.modifiers.ctrl() {
                click_core.begin_typing();
                return None;
            }
            let next = click_core.value_at(event.position.x);
            (next != click_core.value).then(|| emit(Gesture::Changed(next)))
        }));
        behavior.double_click = Some(Rc::new(move |_| {
            core.begin_typing();
            None
        }));
        behavior
    }
}

impl<M: 'static> Element<M> for Slider<M> {
    /// The slider's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// A line of text in a frame, as wide as the room offered.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => 120.0,
        };
        Size::new(width, cx.theme.control_height())
    }

    /// Paints the track, the filled part, the grab and the value, or the text
    /// field while it is typed into.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let typing = self.state.borrow().is_typing();
        if let (true, Some(emit)) = (typing, self.emit.clone()) {
            let mut element = typing_field(Typing {
                id: self.id,
                state: self.state.clone(),
                format: self.format.clone(),
                range: self.range(),
                current: self.value,
                emit,
            });
            element.paint(bounds, cx);
            return;
        }
        let behavior = self.make_behavior(bounds);
        let interaction = cx.region(bounds, behavior);
        let theme = cx.theme;
        let palette = theme.palette;
        let dim = if self.disabled { 0.5 } else { 1.0 };
        paint_frame(
            cx,
            bounds,
            Interaction {
                pressed: interaction.pressed && !self.disabled,
                ..interaction
            },
            None,
        );
        let inner = bounds.inset(theme.metrics.border);
        let travel = (inner.width() - GRAB_WIDTH).max(0.0);
        let grab_x = inner.left() + travel * self.fraction();
        let filled = Rect::from_xywh(
            inner.left(),
            inner.top(),
            grab_x - inner.left(),
            inner.height(),
        );
        cx.rect(
            filled,
            &RectStyle::filled(theme.accent.alpha(0.3 * dim)).rounded(theme.metrics.radius),
        );
        let grab = Rect::from_xywh(grab_x, inner.top(), GRAB_WIDTH, inner.height());
        let grab_color = if interaction.pressed {
            theme.accent
        } else {
            theme.accent.alpha(0.8 * dim)
        };
        cx.rect(
            grab,
            &RectStyle::filled(grab_color).rounded(theme.metrics.radius),
        );
        let shown = self.format.format(self.value);
        draw_text_centered(cx, bounds, &shown, theme.body(), palette.text.alpha(dim));
    }
}
