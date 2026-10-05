//! What a region of the window does with input: the handlers an element
//! registers while it paints, and the chainable setters that fill them in.

use std::any::Any;
use std::rc::Rc;

use crate::geometry::{Point, Rect};
use crate::input::{
    CursorShape, DragEvent, FileDropEvent, FocusId, KeyEvent, MouseButton, PointerEvent, Response,
    WheelEvent,
};

/// A callback taking an event and optionally producing a message.
pub type Handler<E, M> = Rc<dyn Fn(E) -> Option<M>>;

/// A callback given a reference to an event and answering with a [`Response`].
pub type Sink<E, M> = Rc<dyn for<'a> Fn(&'a E) -> Response<M>>;

/// A callback given the typed text and answering with a [`Response`].
pub type TextSink<M> = Rc<dyn for<'a> Fn(&'a str) -> Response<M>>;

/// A callback deciding whether a payload may be dropped.
pub type Accepts = Rc<dyn Fn(&dyn Any) -> bool>;

/// A callback turning a dropped payload and the place it was dropped into a message.
pub type OnDrop<M> = Rc<dyn Fn(&dyn Any, Point) -> Option<M>>;

/// What a drag carries along with the pointer, drawn as a ghost beside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ghost {
    /// An icon glyph shown before the label.
    pub icon: Option<char>,
    /// The text shown.
    pub label: String,
}

impl Ghost {
    /// A ghost showing a label.
    pub fn label(label: impl Into<String>) -> Self {
        Self {
            icon: None,
            label: label.into(),
        }
    }

    /// The ghost with an icon.
    pub fn with_icon(self, icon: char) -> Self {
        Self {
            icon: Some(icon),
            ..self
        }
    }
}

/// A thing that can be picked up and dropped on a [`DropTarget`].
#[derive(Clone)]
pub struct DragSource {
    /// The typed payload, shared with whichever target takes it.
    pub payload: Rc<dyn Any>,
    /// What is drawn beside the pointer while it is carried.
    pub ghost: Ghost,
}

/// A place a [`DragSource`] can be dropped.
pub struct DropTarget<M> {
    /// Whether a payload may be dropped here.
    pub accepts: Accepts,
    /// What dropping a payload sends, given where it was dropped.
    pub on_drop: OnDrop<M>,
}

impl<M> Clone for DropTarget<M> {
    /// Shares the callbacks.
    fn clone(&self) -> Self {
        Self {
            accepts: self.accepts.clone(),
            on_drop: self.on_drop.clone(),
        }
    }
}

/// Everything a region does with the pointer and the keyboard.
///
/// An element builds one while it paints and hands it to
/// [`PaintContext::begin_region`](crate::PaintContext::begin_region). Every
/// field is optional; a region with none of them set does not exist as far as
/// input goes.
pub struct Behavior<M> {
    /// A press and release of the primary button that stay on the region.
    pub click: Option<Handler<PointerEvent, M>>,
    /// A press of the secondary button.
    pub secondary_click: Option<Handler<PointerEvent, M>>,
    /// The second press of a double click of the primary button.
    pub double_click: Option<Handler<PointerEvent, M>>,
    /// A drag that starts on the region.
    pub drag: Option<Handler<DragEvent, M>>,
    /// The button that drags.
    pub drag_button: MouseButton,
    /// How far the pointer moves before a press becomes a drag; the theme's
    /// when unset, zero to start the drag at the press.
    pub drag_threshold: Option<f32>,
    /// The pointer entering or leaving the region.
    pub hover: Option<Handler<bool, M>>,
    /// The wheel turning over the region.
    pub wheel: Option<Sink<WheelEvent, M>>,
    /// A key while the region has keyboard focus.
    pub key: Option<Sink<KeyEvent, M>>,
    /// Typed text while the region has keyboard focus.
    pub text: Option<TextSink<M>>,
    /// A file dropped on the region.
    pub file_drop: Option<Handler<FileDropEvent, M>>,
    /// The name that makes the region a keyboard focus target.
    pub focus: Option<FocusId>,
    /// The region gaining or losing keyboard focus.
    pub focus_change: Option<Handler<bool, M>>,
    /// Whether the region takes focus the first frame it appears.
    pub autofocus: bool,
    /// What a tooltip says after the pointer rests on the region.
    pub tooltip: Option<Rc<str>>,
    /// The cursor shown over the region.
    pub cursor: Option<CursorShape>,
    /// Whether the region stops the pointer reaching what is under it, even
    /// where it has no handler.
    pub opaque: bool,
    /// What the region lets the pointer pick up.
    pub drag_source: Option<DragSource>,
    /// What the region lets the pointer drop.
    pub drop_target: Option<DropTarget<M>>,
    /// Where the system should put the input method window, for a text sink.
    pub ime_area: Option<Rect>,
}

impl<M> Default for Behavior<M> {
    /// A behaviour that does nothing.
    fn default() -> Self {
        Self {
            click: None,
            secondary_click: None,
            double_click: None,
            drag: None,
            drag_button: MouseButton::Left,
            drag_threshold: None,
            hover: None,
            wheel: None,
            key: None,
            text: None,
            file_drop: None,
            focus: None,
            focus_change: None,
            autofocus: false,
            tooltip: None,
            cursor: None,
            opaque: false,
            drag_source: None,
            drop_target: None,
            ime_area: None,
        }
    }
}

impl<M> Clone for Behavior<M> {
    /// Shares the callbacks.
    fn clone(&self) -> Self {
        Self {
            click: self.click.clone(),
            secondary_click: self.secondary_click.clone(),
            double_click: self.double_click.clone(),
            drag: self.drag.clone(),
            drag_button: self.drag_button,
            drag_threshold: self.drag_threshold,
            hover: self.hover.clone(),
            wheel: self.wheel.clone(),
            key: self.key.clone(),
            text: self.text.clone(),
            file_drop: self.file_drop.clone(),
            focus: self.focus,
            focus_change: self.focus_change.clone(),
            autofocus: self.autofocus,
            tooltip: self.tooltip.clone(),
            cursor: self.cursor,
            opaque: self.opaque,
            drag_source: self.drag_source.clone(),
            drop_target: self.drop_target.clone(),
            ime_area: self.ime_area,
        }
    }
}

impl<M> Behavior<M> {
    /// Whether the region does anything at all with input, and so needs to
    /// exist.
    pub fn is_active(&self) -> bool {
        self.click.is_some()
            || self.secondary_click.is_some()
            || self.double_click.is_some()
            || self.drag.is_some()
            || self.hover.is_some()
            || self.wheel.is_some()
            || self.key.is_some()
            || self.text.is_some()
            || self.file_drop.is_some()
            || self.focus.is_some()
            || self.tooltip.is_some()
            || self.cursor.is_some()
            || self.opaque
            || self.drag_source.is_some()
            || self.drop_target.is_some()
    }

    /// Whether the region can take keyboard focus.
    pub fn is_focusable(&self) -> bool {
        self.focus.is_some()
    }
}

/// The setters that fill in a [`Behavior`], chained by value.
///
/// Elements that take input implement [`Interactive::behavior_mut`] and get
/// the whole vocabulary.
pub trait Interactive<M>: Sized {
    /// The behaviour being built.
    fn behavior_mut(&mut self) -> &mut Behavior<M>;

    /// Sends `message` when the region is clicked with the primary button.
    fn on_click(self, message: M) -> Self
    where
        M: Clone + 'static,
    {
        self.on_click_with(move |_| message.clone())
    }

    /// Sends what `build` makes of the click when the region is clicked.
    fn on_click_with(mut self, build: impl Fn(&PointerEvent) -> M + 'static) -> Self {
        self.behavior_mut().click = Some(Rc::new(move |event| Some(build(&event))));
        self
    }

    /// Sends `message` when the secondary button goes down on the region.
    fn on_secondary_click(self, message: M) -> Self
    where
        M: Clone + 'static,
    {
        self.on_secondary_click_with(move |_| message.clone())
    }

    /// Sends what `build` makes of the press when the secondary button goes down.
    fn on_secondary_click_with(mut self, build: impl Fn(&PointerEvent) -> M + 'static) -> Self {
        self.behavior_mut().secondary_click = Some(Rc::new(move |event| Some(build(&event))));
        self
    }

    /// Sends `message` on the second press of a double click.
    fn on_double_click(self, message: M) -> Self
    where
        M: Clone + 'static,
    {
        self.on_double_click_with(move |_| message.clone())
    }

    /// Sends what `build` makes of the press on the second press of a double click.
    fn on_double_click_with(mut self, build: impl Fn(&PointerEvent) -> M + 'static) -> Self {
        self.behavior_mut().double_click = Some(Rc::new(move |event| Some(build(&event))));
        self
    }

    /// Sends what `build` makes of every step of a drag that starts here.
    fn on_drag(mut self, build: impl Fn(DragEvent) -> M + 'static) -> Self {
        self.behavior_mut().drag = Some(Rc::new(move |event| Some(build(event))));
        self
    }

    /// Calls `handle` on every step of a drag that starts here, sending
    /// whatever it answers.
    fn on_drag_with(mut self, handle: impl Fn(DragEvent) -> Option<M> + 'static) -> Self {
        self.behavior_mut().drag = Some(Rc::new(handle));
        self
    }

    /// Drags with another button than the primary one.
    fn drag_button(mut self, button: MouseButton) -> Self {
        self.behavior_mut().drag_button = button;
        self
    }

    /// Starts a drag after the pointer has moved `distance` with the button
    /// down; zero starts it at the press.
    fn drag_threshold(mut self, distance: f32) -> Self {
        self.behavior_mut().drag_threshold = Some(distance);
        self
    }

    /// Sends what `build` makes of the pointer entering (true) or leaving (false).
    fn on_hover(mut self, build: impl Fn(bool) -> M + 'static) -> Self {
        self.behavior_mut().hover = Some(Rc::new(move |over| Some(build(over))));
        self
    }

    /// Offers the wheel to `handle` when it turns over the region.
    fn on_wheel(mut self, handle: impl Fn(&WheelEvent) -> Response<M> + 'static) -> Self {
        self.behavior_mut().wheel = Some(Rc::new(handle));
        self
    }

    /// Offers keys to `handle` while the region has keyboard focus.
    fn on_key(mut self, handle: impl Fn(&KeyEvent) -> Response<M> + 'static) -> Self {
        self.behavior_mut().key = Some(Rc::new(handle));
        self
    }

    /// Offers typed text to `handle` while the region has keyboard focus.
    fn on_text(mut self, handle: impl Fn(&str) -> Response<M> + 'static) -> Self {
        self.behavior_mut().text = Some(Rc::new(handle));
        self
    }

    /// Sends what `build` makes of a file dropped on the region.
    fn on_file_drop(mut self, build: impl Fn(&FileDropEvent) -> M + 'static) -> Self {
        self.behavior_mut().file_drop = Some(Rc::new(move |event| Some(build(&event))));
        self
    }

    /// Makes the region a keyboard focus target under a stable name.
    fn focusable(mut self, id: FocusId) -> Self {
        self.behavior_mut().focus = Some(id);
        self
    }

    /// Sends what `build` makes of the region gaining (true) or losing (false) focus.
    fn on_focus_change(mut self, build: impl Fn(bool) -> M + 'static) -> Self {
        self.behavior_mut().focus_change = Some(Rc::new(move |gained| Some(build(gained))));
        self
    }

    /// Takes keyboard focus the first frame the region appears.
    fn autofocus(mut self) -> Self {
        self.behavior_mut().autofocus = true;
        self
    }

    /// Shows `text` after the pointer rests on the region.
    fn tooltip(mut self, text: impl AsRef<str>) -> Self {
        self.behavior_mut().tooltip = Some(Rc::from(text.as_ref()));
        self
    }

    /// Shows a cursor over the region.
    fn cursor(mut self, shape: CursorShape) -> Self {
        self.behavior_mut().cursor = Some(shape);
        self
    }

    /// Stops the pointer reaching what is under the region.
    fn block_pointer(mut self) -> Self {
        self.behavior_mut().opaque = true;
        self
    }

    /// Lets the pointer pick up `payload`, drawing `ghost` beside it.
    fn drag_source<T: 'static>(mut self, payload: T, ghost: Ghost) -> Self {
        self.behavior_mut().drag_source = Some(DragSource {
            payload: Rc::new(payload),
            ghost,
        });
        self
    }

    /// Lets the pointer drop a `P` here when `accepts` allows it, sending what
    /// `on_drop` makes of it and of where it was dropped.
    fn drop_target<P: 'static>(
        mut self,
        accepts: impl Fn(&P) -> bool + 'static,
        on_drop: impl Fn(&P, Point) -> M + 'static,
    ) -> Self {
        self.behavior_mut().drop_target = Some(DropTarget {
            accepts: Rc::new(move |payload| payload.downcast_ref::<P>().is_some_and(&accepts)),
            on_drop: Rc::new(move |payload, at| {
                payload
                    .downcast_ref::<P>()
                    .map(|payload| on_drop(payload, at))
            }),
        });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A holder of a behaviour for exercising the setters.
    struct Probe(Behavior<u32>);

    impl Interactive<u32> for Probe {
        /// The behaviour being built.
        fn behavior_mut(&mut self) -> &mut Behavior<u32> {
            &mut self.0
        }
    }

    /// An empty behaviour is inactive and each setter activates it.
    #[test]
    fn setters_activate() {
        assert!(!Behavior::<u32>::default().is_active());
        let click = Probe(Behavior::default()).on_click(3).0;
        assert!(click.is_active());
        let tooltip = Probe(Behavior::default()).tooltip("hi").0;
        assert!(tooltip.is_active());
        let focus = Probe(Behavior::default()).focusable(FocusId::named("x")).0;
        assert!(focus.is_focusable());
    }

    /// A click handler sends the fixed message.
    #[test]
    fn click_sends_message() {
        let behavior = Probe(Behavior::default()).on_click(7).0;
        let event = PointerEvent {
            position: Point::ZERO,
            button: MouseButton::Left,
            modifiers: Default::default(),
            clicks: 1,
        };
        let handler = behavior.click.clone();
        assert_eq!(handler.and_then(|handler| handler(event)), Some(7));
    }

    /// A typed drop target accepts only its payload type and condition.
    #[test]
    fn drop_target_is_typed() {
        let behavior = Probe(Behavior::default())
            .drop_target::<u8>(|value| *value > 1, |value, _| u32::from(*value))
            .0;
        let target = behavior.drop_target.clone();
        let Some(target) = target else {
            panic!("no target");
        };
        assert!((target.accepts)(&5_u8));
        assert!(!(target.accepts)(&1_u8));
        assert!(!(target.accepts)(&"text"));
        assert_eq!((target.on_drop)(&5_u8, Point::ZERO), Some(5));
        assert_eq!((target.on_drop)(&"x", Point::ZERO), None);
    }
}
