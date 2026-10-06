//! Tests of the value, list and tree widgets: event sequences through a
//! [`Gui`] with no window or device.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use voxel_window::{Event, EventKind};

use crate::*;

/// The messages the test trees send.
#[derive(Clone, Debug, PartialEq)]
enum Msg {
    /// A step of a drag value or slider.
    Edit(Gesture<f64>),
    /// A step of one component of a vector.
    Axis(usize, Gesture<f64>),
    /// A combo item chosen.
    Picked(usize),
    /// A row clicked, with the modifier bits held.
    Click(usize, u32),
    /// A row's arrow asking for an open state.
    Toggle(usize, bool),
    /// A key the list offered.
    Key(PhysicalKey),
    /// Something dropped on a row in a zone.
    Drop(usize, u32, RowZone),
    /// A rename committed.
    Renamed(String),
    /// A rename cancelled.
    RenameCancelled,
    /// A click on the empty part of a list.
    Background,
    /// A flag changed.
    Flag(bool),
    /// A button pressed.
    Pressed(&'static str),
    /// A secondary click on a row.
    Context(usize),
    /// A table header clicked.
    Sort(usize),
    /// A step of a colour edit.
    Color(Gesture<Rgba>),
}

/// A gui and the clock and window the tests drive it with.
struct Harness {
    /// The driver.
    gui: Gui<Msg>,
    /// The time of the next event.
    time: Duration,
}

/// The size of the test window.
const WINDOW: Size = Size::new(400.0, 300.0);

impl Harness {
    /// A harness over a new gui.
    fn new() -> Self {
        Self {
            gui: Gui::new(Theme::default()),
            time: Duration::ZERO,
        }
    }

    /// Paints a frame of a tree.
    fn frame<E: Element<Msg>>(&mut self, mut build: impl FnMut() -> E) {
        self.gui.set_time(self.time);
        self.gui.frame(WINDOW, 1.0, |_| build());
    }

    /// Advances the clock.
    fn advance(&mut self, millis: u64) {
        self.time += Duration::from_millis(millis);
        self.gui.set_time(self.time);
    }

    /// Sends an event.
    fn send(&mut self, event: Event) -> Vec<Msg> {
        self.gui.set_time(self.time);
        self.gui.event(&event)
    }

    /// Moves the pointer.
    fn move_to(&mut self, x: f32, y: f32) -> Vec<Msg> {
        self.send(Event {
            x,
            y,
            ..Event::of(EventKind::PointerMoved)
        })
    }

    /// Presses or releases the primary button with modifiers held.
    fn button(&mut self, pressed: bool, x: f32, y: f32, modifiers: u32) -> Vec<Msg> {
        self.send(Event {
            x,
            y,
            pressed,
            modifiers: Modifiers(modifiers),
            ..Event::of(EventKind::MouseButton)
        })
    }

    /// Moves to a point and clicks it with modifiers held.
    fn click_with(&mut self, x: f32, y: f32, modifiers: u32) -> Vec<Msg> {
        let mut messages = self.move_to(x, y);
        messages.extend(self.button(true, x, y, modifiers));
        messages.extend(self.button(false, x, y, modifiers));
        messages
    }

    /// Moves to a point and clicks it.
    fn click(&mut self, x: f32, y: f32) -> Vec<Msg> {
        self.click_with(x, y, 0)
    }

    /// Presses a key with modifiers.
    fn key(&mut self, key: PhysicalKey, modifiers: u32) -> Vec<Msg> {
        self.send(Event {
            key,
            pressed: true,
            modifiers: Modifiers(modifiers),
            ..Event::of(EventKind::Key)
        })
    }

    /// Types text.
    fn typed(&mut self, text: &str) -> Vec<Msg> {
        self.send(Event {
            text: text.to_owned(),
            ..Event::of(EventKind::Text)
        })
    }

    /// Drags the primary button from one point to another in steps, collecting
    /// every message; the button stays down when `release` is false.
    fn drag(&mut self, from: Point, to: Point, release: bool) -> Vec<Msg> {
        let mut messages = self.move_to(from.x, from.y);
        messages.extend(self.button(true, from.x, from.y, 0));
        for step in 1..=4 {
            let t = step as f32 / 4.0;
            messages
                .extend(self.move_to(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t));
        }
        if release {
            messages.extend(self.button(false, to.x, to.y, 0));
        }
        messages
    }
}

/// A root that fills the window around `child`.
fn root(child: impl IntoElement<Msg>) -> Div<Msg> {
    v_flex().full().child(child)
}

/// The values of the `Changed` gestures among messages.
fn changes(messages: &[Msg]) -> Vec<f64> {
    messages
        .iter()
        .filter_map(|message| match message {
            Msg::Edit(Gesture::Changed(value)) | Msg::Axis(_, Gesture::Changed(value)) => {
                Some(*value)
            }
            _ => None,
        })
        .collect()
}

/// A drag value of 1.0 at the top of the window, 200 wide.
fn value_box(state: &DragHandle, value: f64) -> impl Element<Msg> + use<> {
    root(
        drag_value::<Msg>(FocusId::named("box"), state.clone(), value)
            .w(200.0)
            .speed(0.5)
            .range(ValueRange::between(-10.0, 10.0))
            .format(NumberFormat::decimals(2))
            .on_gesture(Msg::Edit),
    )
}

/// Dragging sideways sends Started, one Changed per new value and Ended.
#[test]
fn drag_value_gesture_phases() {
    let state = drag_state();
    let mut harness = Harness::new();
    harness.frame(|| value_box(&state, 1.0));
    let messages = harness.drag(Point::new(100.0, 12.0), Point::new(108.0, 12.0), true);
    assert_eq!(messages.first(), Some(&Msg::Edit(Gesture::Started)));
    assert_eq!(
        messages.last(),
        Some(&Msg::Edit(Gesture::Ended { committed: true }))
    );
    let values = changes(&messages);
    assert!(!values.is_empty());
    assert!(values.windows(2).all(|pair| pair[0] < pair[1]));
    assert!((values[values.len() - 1] - (1.0 + 4.0)).abs() < 1.5);
}

/// A drag is held inside the range and rounds to the format.
#[test]
fn drag_value_clamps_and_rounds() {
    let state = drag_state();
    let mut harness = Harness::new();
    harness.frame(|| value_box(&state, 9.0));
    let messages = harness.drag(Point::new(20.0, 12.0), Point::new(180.0, 12.0), true);
    let values = changes(&messages);
    assert_eq!(values.last(), Some(&10.0));
    assert!(values.iter().all(|value| *value <= 10.0));
    let left = drag_state();
    let mut harness = Harness::new();
    harness.frame(|| value_box(&left, 1.0));
    let messages = harness.drag(Point::new(180.0, 12.0), Point::new(20.0, 12.0), true);
    assert_eq!(changes(&messages).last(), Some(&-10.0));
}

/// A click that does not move changes nothing and sends nothing.
#[test]
fn drag_value_click_is_silent() {
    let state = drag_state();
    let mut harness = Harness::new();
    harness.frame(|| value_box(&state, 1.0));
    assert!(harness.click(100.0, 12.0).is_empty());
    assert!(!state.borrow().is_typing());
}

/// A drag with Shift held is faster than one without.
#[test]
fn drag_value_shift_is_faster() {
    let plain = {
        let state = drag_state();
        let mut harness = Harness::new();
        harness.frame(|| value_box(&state, 0.0));
        changes(&harness.drag(Point::new(50.0, 12.0), Point::new(60.0, 12.0), true))
    };
    let fast = {
        let state = drag_state();
        let mut harness = Harness::new();
        harness.frame(|| value_box(&state, 0.0));
        harness.move_to(50.0, 12.0);
        let mut messages = harness.button(true, 50.0, 12.0, Modifiers::SHIFT);
        for step in 1..=5 {
            let x = 50.0 + 2.0 * step as f32;
            messages.extend(harness.send(Event {
                x,
                y: 12.0,
                modifiers: Modifiers(Modifiers::SHIFT),
                ..Event::of(EventKind::PointerMoved)
            }));
        }
        messages.extend(harness.button(false, 60.0, 12.0, Modifiers::SHIFT));
        changes(&messages)
    };
    assert!(fast.last().copied().unwrap_or(0.0) > plain.last().copied().unwrap_or(0.0));
}

/// Escape during a drag ends it uncommitted.
#[test]
fn drag_value_escape_cancels() {
    let state = drag_state();
    let mut harness = Harness::new();
    harness.frame(|| value_box(&state, 1.0));
    harness.drag(Point::new(100.0, 12.0), Point::new(110.0, 12.0), false);
    let messages = harness.key(PhysicalKey::Escape, 0);
    assert_eq!(
        messages,
        vec![Msg::Edit(Gesture::Ended { committed: false })]
    );
}

/// Double click turns the box into a field; typing and Enter commit one
/// value.
#[test]
fn drag_value_double_click_types_a_value() {
    let state = drag_state();
    let mut harness = Harness::new();
    harness.frame(|| value_box(&state, 1.0));
    harness.click(100.0, 12.0);
    harness.advance(100);
    harness.click(100.0, 12.0);
    assert!(state.borrow().is_typing());
    harness.frame(|| value_box(&state, 1.0));
    assert_eq!(harness.gui.focused(), Some(FocusId::named("box")));
    harness.typed("3.5");
    harness.frame(|| value_box(&state, 1.0));
    let messages = harness.key(PhysicalKey::Enter, 0);
    assert_eq!(messages, vec![Msg::Edit(Gesture::Changed(3.5))]);
    assert!(!state.borrow().is_typing());
}

/// Control click types too, Escape leaves the value alone and a typed value
/// is held in range.
#[test]
fn drag_value_ctrl_click_and_escape() {
    let state = drag_state();
    let mut harness = Harness::new();
    harness.frame(|| value_box(&state, 1.0));
    harness.click_with(100.0, 12.0, Modifiers::CONTROL);
    assert!(state.borrow().is_typing());
    harness.frame(|| value_box(&state, 1.0));
    let messages = harness.key(PhysicalKey::Escape, 0);
    assert_eq!(
        messages,
        vec![Msg::Edit(Gesture::Ended { committed: false })]
    );
    assert!(!state.borrow().is_typing());

    harness.frame(|| value_box(&state, 1.0));
    harness.click_with(100.0, 12.0, Modifiers::CONTROL);
    harness.frame(|| value_box(&state, 1.0));
    harness.typed("99");
    harness.frame(|| value_box(&state, 1.0));
    let messages = harness.key(PhysicalKey::Enter, 0);
    assert_eq!(messages, vec![Msg::Edit(Gesture::Changed(10.0))]);
}

/// Typing the value already there, or nonsense, ends uncommitted.
#[test]
fn drag_value_typing_without_change_is_not_committed() {
    let state = drag_state();
    let mut harness = Harness::new();
    harness.frame(|| value_box(&state, 1.0));
    harness.click_with(100.0, 12.0, Modifiers::CONTROL);
    harness.frame(|| value_box(&state, 1.0));
    let messages = harness.key(PhysicalKey::Enter, 0);
    assert_eq!(
        messages,
        vec![Msg::Edit(Gesture::Ended { committed: false })]
    );
    harness.frame(|| value_box(&state, 1.0));
    harness.click_with(100.0, 12.0, Modifiers::CONTROL);
    harness.frame(|| value_box(&state, 1.0));
    harness.typed("abc");
    harness.frame(|| value_box(&state, 1.0));
    let messages = harness.key(PhysicalKey::Enter, 0);
    assert_eq!(
        messages,
        vec![Msg::Edit(Gesture::Ended { committed: false })]
    );
}

/// Clicking elsewhere while typing commits what was typed.
#[test]
fn drag_value_blur_commits() {
    let state = drag_state();
    let mut harness = Harness::new();
    let build = |state: &DragHandle| {
        v_flex()
            .full()
            .child(
                drag_value::<Msg>(FocusId::named("box"), state.clone(), 1.0)
                    .w(200.0)
                    .on_gesture(Msg::Edit),
            )
            .child(button::<Msg>("elsewhere").focusable(FocusId::named("other")))
    };
    harness.frame(|| build(&state));
    harness.click_with(100.0, 12.0, Modifiers::CONTROL);
    harness.frame(|| build(&state));
    harness.typed("2");
    harness.frame(|| build(&state));
    let messages = harness.click(20.0, 36.0);
    assert_eq!(messages, vec![Msg::Edit(Gesture::Changed(2.0))]);
    assert!(!state.borrow().is_typing());
}

/// Each component of a vector reports its own axis.
#[test]
fn vector_drag_reports_axes() {
    let states = [drag_state(), drag_state(), drag_state()];
    let mut harness = Harness::new();
    let build = || {
        root(
            vector_drag::<Msg>(FocusId::named("vec"), states.clone(), [1.0, 2.0, 3.0])
                .on_gesture(Msg::Axis),
        )
    };
    harness.frame(build);
    let messages = harness.drag(Point::new(200.0, 12.0), Point::new(230.0, 12.0), true);
    assert_eq!(messages.first(), Some(&Msg::Axis(1, Gesture::Started)));
    assert_eq!(
        messages.last(),
        Some(&Msg::Axis(1, Gesture::Ended { committed: true }))
    );
    let messages = harness.drag(Point::new(380.0, 12.0), Point::new(350.0, 12.0), true);
    assert_eq!(messages.first(), Some(&Msg::Axis(2, Gesture::Started)));
    assert!(changes(&messages).iter().all(|value| *value < 3.0));
}

/// A slider from 0 to 10, 200 wide.
fn slider_box(state: &DragHandle, value: f64) -> impl Element<Msg> + use<> {
    root(
        slider::<Msg>(FocusId::named("slider"), state.clone(), value, 0.0, 10.0)
            .w(200.0)
            .format(NumberFormat::decimals(2))
            .on_gesture(Msg::Edit),
    )
}

/// A click puts the value at the pointer in one standalone change.
#[test]
fn slider_click_sets_the_value() {
    let state = drag_state();
    let mut harness = Harness::new();
    harness.frame(|| slider_box(&state, 0.0));
    let messages = harness.click(100.0, 12.0);
    assert_eq!(messages, vec![Msg::Edit(Gesture::Changed(5.0))]);
}

/// Dragging follows the pointer between Started and Ended.
#[test]
fn slider_drag_follows_the_pointer() {
    let state = drag_state();
    let mut harness = Harness::new();
    harness.frame(|| slider_box(&state, 0.0));
    let messages = harness.drag(Point::new(20.0, 12.0), Point::new(180.0, 12.0), true);
    assert_eq!(messages.first(), Some(&Msg::Edit(Gesture::Started)));
    assert_eq!(
        messages.last(),
        Some(&Msg::Edit(Gesture::Ended { committed: true }))
    );
    let values = changes(&messages);
    assert!(values.windows(2).all(|pair| pair[0] < pair[1]));
    assert!((values[values.len() - 1] - 9.1).abs() < 0.3);
    let past = harness.drag(Point::new(100.0, 12.0), Point::new(399.0, 12.0), true);
    assert_eq!(changes(&past).last(), Some(&10.0));
}

/// Control click types a value into a slider, which is held in its range.
#[test]
fn slider_types_a_value() {
    let state = drag_state();
    let mut harness = Harness::new();
    harness.frame(|| slider_box(&state, 0.0));
    harness.click_with(100.0, 12.0, Modifiers::CONTROL);
    harness.frame(|| slider_box(&state, 0.0));
    harness.typed("42");
    harness.frame(|| slider_box(&state, 0.0));
    let messages = harness.key(PhysicalKey::Enter, 0);
    assert_eq!(messages, vec![Msg::Edit(Gesture::Changed(10.0))]);
}

/// A combo box of three items, 150 wide, with the first chosen.
fn combo_box(
    state: &ComboHandle,
    selected: Option<usize>,
    searchable: bool,
) -> impl Element<Msg> + use<> {
    let mut combo = combo::<Msg, _>(
        FocusId::named("combo"),
        state.clone(),
        [
            ComboItem::new("Red"),
            ComboItem::new("Green"),
            ComboItem::new("Greyscale"),
            ComboItem::new("Blue").disabled(),
        ],
        selected,
    )
    .w(150.0)
    .on_select(Msg::Picked);
    if searchable {
        combo = combo.searchable();
    }
    root(combo)
}

/// The centre of the row `index` of a popup that opened under a box at the top.
fn popup_row(index: usize, searchable: bool) -> (f32, f32) {
    let search = if searchable { 24.0 + 3.0 } else { 0.0 };
    (60.0, 24.0 + 3.0 + search + index as f32 * 22.0 + 11.0)
}

/// A click opens the popup; clicking a row chooses it and closes the popup.
#[test]
fn combo_click_chooses() {
    let state = combo_state();
    let mut harness = Harness::new();
    harness.frame(|| combo_box(&state, Some(0), false));
    assert!(harness.click(40.0, 12.0).is_empty());
    assert!(state.borrow().is_open());
    harness.frame(|| combo_box(&state, Some(0), false));
    let (x, y) = popup_row(1, false);
    assert_eq!(harness.click(x, y), vec![Msg::Picked(1)]);
    assert!(!state.borrow().is_open());
}

/// A disabled item cannot be chosen.
#[test]
fn combo_disabled_item_is_inert() {
    let state = combo_state();
    let mut harness = Harness::new();
    harness.frame(|| combo_box(&state, Some(0), false));
    harness.click(40.0, 12.0);
    harness.frame(|| combo_box(&state, Some(0), false));
    let (x, y) = popup_row(3, false);
    assert!(harness.click(x, y).is_empty());
    assert!(state.borrow().is_open());
}

/// A press outside the popup, or Escape, closes it without a choice.
#[test]
fn combo_dismiss() {
    let state = combo_state();
    let mut harness = Harness::new();
    harness.frame(|| combo_box(&state, Some(0), false));
    harness.click(40.0, 12.0);
    harness.frame(|| combo_box(&state, Some(0), false));
    assert!(harness.click(300.0, 200.0).is_empty());
    assert!(!state.borrow().is_open());

    harness.frame(|| combo_box(&state, Some(0), false));
    harness.click(40.0, 12.0);
    harness.frame(|| combo_box(&state, Some(0), false));
    assert!(harness.key(PhysicalKey::Escape, 0).is_empty());
    assert!(!state.borrow().is_open());

    harness.frame(|| combo_box(&state, Some(0), false));
    harness.click(40.0, 12.0);
    harness.frame(|| combo_box(&state, Some(0), false));
    harness.click(40.0, 12.0);
    assert!(!state.borrow().is_open());
}

/// The arrow keys move the highlight, skipping disabled items, and Enter
/// chooses it.
#[test]
fn combo_keyboard() {
    let state = combo_state();
    let mut harness = Harness::new();
    harness.frame(|| combo_box(&state, Some(0), false));
    harness.click(40.0, 12.0);
    harness.frame(|| combo_box(&state, Some(0), false));
    harness.key(PhysicalKey::Down, 0);
    harness.key(PhysicalKey::Down, 0);
    harness.key(PhysicalKey::Down, 0);
    assert_eq!(state.borrow().highlighted(), 2);
    harness.key(PhysicalKey::Up, 0);
    assert_eq!(state.borrow().highlighted(), 1);
    assert_eq!(harness.key(PhysicalKey::Enter, 0), vec![Msg::Picked(1)]);
    assert!(!state.borrow().is_open());
}

/// A focused closed combo steps through its items with the arrow keys.
#[test]
fn combo_closed_arrows_step() {
    let state = combo_state();
    let mut harness = Harness::new();
    harness.frame(|| combo_box(&state, Some(1), false));
    harness.gui.focus(FocusId::named("combo"));
    harness.frame(|| combo_box(&state, Some(1), false));
    assert_eq!(harness.key(PhysicalKey::Down, 0), vec![Msg::Picked(2)]);
    assert_eq!(harness.key(PhysicalKey::Up, 0), vec![Msg::Picked(0)]);
}

/// A search field keeps the matching items and Enter chooses the first.
#[test]
fn combo_search_filters() {
    let state = combo_state();
    let mut harness = Harness::new();
    harness.frame(|| combo_box(&state, None, true));
    harness.click(40.0, 12.0);
    harness.frame(|| combo_box(&state, None, true));
    assert_eq!(
        harness.gui.focused(),
        Some(FocusId::named("combo").indexed(2))
    );
    harness.typed("grey");
    harness.frame(|| combo_box(&state, None, true));
    assert_eq!(state.borrow().filter_text(), "grey");
    assert_eq!(harness.key(PhysicalKey::Enter, 0), vec![Msg::Picked(2)]);

    harness.frame(|| combo_box(&state, Some(2), true));
    harness.click(40.0, 12.0);
    harness.frame(|| combo_box(&state, Some(2), true));
    harness.typed("gre");
    harness.frame(|| combo_box(&state, Some(2), true));
    harness.key(PhysicalKey::Down, 0);
    assert_eq!(harness.key(PhysicalKey::Enter, 0), vec![Msg::Picked(2)]);
}

/// Filtering ignores case and keeps the original positions.
#[test]
fn filter_items_keeps_positions() {
    let items = [
        ComboItem::new("Alpha"),
        ComboItem::new("beta"),
        ComboItem::new("ALPHABET"),
    ];
    assert_eq!(filter_items(&items, "alpha"), vec![0, 2]);
    assert_eq!(filter_items(&items, " "), vec![0, 1, 2]);
    assert!(filter_items(&items, "zz").is_empty());
}

/// A model of rows `0..count` all at depth `depth(i)`.
fn tree_rows(
    scroll: &ScrollHandle,
    count: usize,
    built: &Rc<RefCell<Vec<usize>>>,
) -> impl Element<Msg> + use<> {
    let built = built.clone();
    root(
        row_list::<Msg, _>(
            FocusId::named("tree"),
            scroll.clone(),
            count,
            22.0,
            move |index| {
                built.borrow_mut().push(index);
                let branch = index % 3 == 0;
                let mut row = tree_row::<Msg>(index % 2, format!("Node {index}"))
                    .icon(icons::ENTITY)
                    .on_click_with(move |event| Msg::Click(index, event.modifiers.0))
                    .on_toggle(move |open, _| Msg::Toggle(index, open));
                if branch {
                    row = row.branch(index % 2 == 0);
                }
                row
            },
        )
        .on_key(|key| TreeKey::from_event(key).map(|_| Msg::Key(key.key)))
        .on_background_click(|_| Msg::Background),
    )
}

/// Only the rows in sight are built, and scrolling moves the window.
#[test]
fn row_list_builds_only_visible_rows() {
    let scroll = scroll_state();
    let built = Rc::new(RefCell::new(Vec::new()));
    let mut harness = Harness::new();
    harness.frame(|| tree_rows(&scroll, 100_000, &built));
    {
        let rows = built.borrow();
        assert!(!rows.is_empty());
        assert!(rows.len() <= 15, "{} rows built", rows.len());
        assert_eq!(rows.iter().copied().min(), Some(0));
    }
    harness.move_to(100.0, 100.0);
    harness.send(Event {
        dy: -3.0,
        ..Event::of(EventKind::MouseWheel)
    });
    built.borrow_mut().clear();
    harness.frame(|| tree_rows(&scroll, 100_000, &built));
    let rows = built.borrow();
    assert_eq!(rows.iter().copied().min(), Some(5));
    assert!(rows.len() <= 15);
    assert!(scroll.get().content.height >= 2_200_000.0);
}

/// A click reports its row and the modifiers held; the arrow reports the open
/// state it asks for and does not select.
#[test]
fn tree_row_click_and_arrow() {
    let scroll = scroll_state();
    let built = Rc::new(RefCell::new(Vec::new()));
    let mut harness = Harness::new();
    harness.frame(|| tree_rows(&scroll, 10, &built));
    assert_eq!(harness.click(150.0, 33.0), vec![Msg::Click(1, 0)]);
    assert_eq!(
        harness.click_with(150.0, 55.0, Modifiers::CONTROL),
        vec![Msg::Click(2, Modifiers::CONTROL)]
    );
    assert_eq!(
        harness.click_with(150.0, 77.0, Modifiers::SHIFT | Modifiers::CONTROL),
        vec![Msg::Click(3, Modifiers::SHIFT | Modifiers::CONTROL)]
    );
    assert_eq!(harness.click(12.0, 11.0), vec![Msg::Toggle(0, false)]);
    assert_eq!(harness.click(26.0, 77.0), vec![Msg::Toggle(3, true)]);
    assert_eq!(harness.click(300.0, 250.0), vec![Msg::Background]);
}

/// Arrow keys reach the list's key handler once a row has focused it.
#[test]
fn tree_keys_reach_the_list() {
    let scroll = scroll_state();
    let built = Rc::new(RefCell::new(Vec::new()));
    let mut harness = Harness::new();
    harness.frame(|| tree_rows(&scroll, 10, &built));
    harness.click(150.0, 33.0);
    harness.frame(|| tree_rows(&scroll, 10, &built));
    assert_eq!(harness.gui.focused(), Some(FocusId::named("tree")));
    assert_eq!(
        harness.key(PhysicalKey::Down, 0),
        vec![Msg::Key(PhysicalKey::Down)]
    );
    assert!(harness.key(PhysicalKey::A, 0).is_empty());
}

/// Rows to drag between: row 0 is a source, rows 1 to 3 take drops.
fn drag_rows() -> impl Element<Msg> + use<> {
    root(row_list::<Msg, _>(
        FocusId::named("drag"),
        scroll_state(),
        4,
        22.0,
        |index| {
            let mut row = tree_row::<Msg>(0, format!("Row {index}"));
            if index == 0 {
                row = row.drag_source(7_u32, Ghost::label("Row 0"));
            } else {
                row = row.on_drop::<u32>(
                    if index == 3 {
                        RowZones::INSIDE
                    } else {
                        RowZones::ALL
                    },
                    |_| true,
                    move |payload, zone| Msg::Drop(index, *payload, zone),
                );
            }
            row
        },
    ))
}

/// A drop lands in the zone of the row it falls on: the gap above, the row, or
/// the gap below.
#[test]
fn tree_row_drop_zones() {
    let mut harness = Harness::new();
    harness.frame(drag_rows);
    let first = harness.drag(Point::new(100.0, 11.0), Point::new(100.0, 24.0), true);
    assert_eq!(first, vec![Msg::Drop(1, 7, RowZone::Before)]);
    let inside = harness.drag(Point::new(100.0, 11.0), Point::new(100.0, 33.0), true);
    assert_eq!(inside, vec![Msg::Drop(1, 7, RowZone::Inside)]);
    let after = harness.drag(Point::new(100.0, 11.0), Point::new(100.0, 41.0), true);
    assert_eq!(after, vec![Msg::Drop(1, 7, RowZone::After)]);
    let only_inside = harness.drag(Point::new(100.0, 11.0), Point::new(100.0, 67.0), true);
    assert_eq!(only_inside, vec![Msg::Drop(3, 7, RowZone::Inside)]);
    let nothing = harness.drag(Point::new(100.0, 11.0), Point::new(100.0, 150.0), true);
    assert!(nothing.is_empty());
}

/// The zone of a point down a row follows the quarters, and the zones a row
/// refuses fall to the neighbour.
#[test]
fn row_zone_quarters() {
    assert_eq!(row_zone(0.1, RowZones::ALL), Some(RowZone::Before));
    assert_eq!(row_zone(0.5, RowZones::ALL), Some(RowZone::Inside));
    assert_eq!(row_zone(0.9, RowZones::ALL), Some(RowZone::After));
    assert_eq!(row_zone(0.1, RowZones::INSIDE), Some(RowZone::Inside));
    assert_eq!(row_zone(0.2, RowZones::GAPS), Some(RowZone::Before));
    assert_eq!(row_zone(0.7, RowZones::GAPS), Some(RowZone::After));
    let none = RowZones {
        before: false,
        inside: false,
        after: false,
    };
    assert_eq!(row_zone(0.5, none), None);
}

/// A row being renamed shows a focused field; Enter commits and Escape
/// cancels.
#[test]
fn tree_row_rename() {
    let state = field_state("old", false);
    let build = |state: &FieldHandle| {
        root(row_list::<Msg, _>(
            FocusId::named("rename-list"),
            scroll_state(),
            1,
            22.0,
            {
                let state = state.clone();
                move |_| {
                    tree_row::<Msg>(0, "old").rename(
                        FocusId::named("rename"),
                        state.clone(),
                        |text| Msg::Renamed(text.to_owned()),
                        || Msg::RenameCancelled,
                    )
                }
            },
        ))
    };
    let mut harness = Harness::new();
    harness.frame(|| build(&state));
    assert_eq!(harness.gui.focused(), Some(FocusId::named("rename")));
    harness.typed("er");
    harness.frame(|| build(&state));
    assert_eq!(
        harness.key(PhysicalKey::Enter, 0),
        vec![Msg::Renamed("older".to_owned())]
    );
    assert_eq!(
        harness.key(PhysicalKey::Escape, 0),
        vec![Msg::RenameCancelled]
    );
}

/// A selectable reports clicks with modifiers, double clicks and secondary
/// clicks.
#[test]
fn selectable_reports_clicks() {
    let build = || {
        root(
            selectable::<Msg>("Item", false)
                .icon(icons::FILE)
                .trailing("1 KB")
                .on_click_with(|event| Msg::Click(0, event.modifiers.0))
                .on_double_click(Msg::Pressed("open"))
                .on_secondary_click(Msg::Context(0)),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    assert_eq!(
        harness.click_with(50.0, 10.0, Modifiers::SHIFT),
        vec![Msg::Click(0, Modifiers::SHIFT)]
    );
    harness.advance(50);
    let second = harness.click(50.0, 10.0);
    assert!(second.contains(&Msg::Pressed("open")));
    harness.advance(2000);
    harness.move_to(50.0, 10.0);
    let messages = harness.send(Event {
        x: 50.0,
        y: 10.0,
        pressed: true,
        button: MouseButton::Right,
        ..Event::of(EventKind::MouseButton)
    });
    assert_eq!(messages, vec![Msg::Context(0)]);
}

/// A checkbox row toggles by clicking anywhere on it.
#[test]
fn check_row_toggles() {
    let build = || root(check_row::<Msg>("Enabled", false).on_toggle(Msg::Flag));
    let mut harness = Harness::new();
    harness.frame(build);
    assert_eq!(harness.click(200.0, 12.0), vec![Msg::Flag(true)]);
}

/// A toggle button reports its click; a disabled one does not.
#[test]
fn toggle_button_clicks() {
    let build = |disabled: bool| {
        root(
            h_flex().child(
                toggle_button::<Msg>(icons::MOVE, true)
                    .disabled(disabled)
                    .on_click(Msg::Pressed("move")),
            ),
        )
    };
    let mut harness = Harness::new();
    harness.frame(|| build(false));
    assert_eq!(harness.click(10.0, 10.0), vec![Msg::Pressed("move")]);
    harness.frame(|| build(true));
    assert!(harness.click(10.0, 10.0).is_empty());
}

/// Clicking a header's bar toggles it, clicking a button on the bar does not,
/// and the enable checkbox reports on its own.
#[test]
fn collapsing_header_regions() {
    let build = |open: bool, enabled: bool| {
        root(
            collapsing_header::<Msg>("Light", open)
                .enable_check(enabled, Msg::Flag)
                .on_toggle(|open| Msg::Toggle(0, open))
                .trailing(icon_button::<Msg>(icons::TRASH).on_click(Msg::Pressed("remove")))
                .body(text("Body")),
        )
    };
    let mut harness = Harness::new();
    harness.frame(|| build(false, true));
    assert_eq!(harness.click(100.0, 12.0), vec![Msg::Toggle(0, true)]);
    assert_eq!(
        harness.click(392.0 - 8.0, 12.0),
        vec![Msg::Pressed("remove")]
    );
    assert_eq!(harness.click(31.0, 12.0), vec![Msg::Flag(false)]);
    harness.frame(|| build(true, true));
    assert_eq!(harness.click(100.0, 12.0), vec![Msg::Toggle(0, false)]);
}

/// A header's bar can be a drag source and a drop target to reorder sections.
#[test]
fn collapsing_header_reorders() {
    let build = || {
        root(
            v_flex()
                .child(
                    collapsing_header::<Msg>("First", false)
                        .drag_source(1_u32, Ghost::label("First")),
                )
                .child(
                    collapsing_header::<Msg>("Second", false).drop_target::<u32>(
                        |_| true,
                        |payload, _| Msg::Drop(1, *payload, RowZone::Inside),
                    ),
                ),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    let messages = harness.drag(Point::new(150.0, 12.0), Point::new(150.0, 36.0), true);
    assert_eq!(messages, vec![Msg::Drop(1, 1, RowZone::Inside)]);
}

/// Separators, progress bars, spinners and tooltips lay out and paint.
#[test]
fn small_controls_paint() {
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            v_flex()
                .child(separator())
                .child(separator_text("Section"))
                .child(progress_bar(Some(0.4)).overlay("40%"))
                .child(progress_bar(None))
                .child(spinner(8.0))
                .child(tooltip(button::<Msg>("Hover me"), "A tooltip")),
        )
    });
    assert!(!harness.gui.draw_output().is_empty());
    assert!(harness.gui.next_wake().is_some());
    harness.move_to(20.0, 120.0);
    harness.advance(10);
    assert!(harness.gui.next_wake().is_some());
}

/// A cell holding text.
fn cell(content: &str) -> Box<dyn Element<Msg>> {
    Box::new(text(content.to_owned()))
}

/// The columns of the test table: a stretching name, a fixed sortable size
/// and a narrower stretching kind.
fn test_columns() -> Vec<Column> {
    vec![
        Column::stretch("Name", 2.0),
        Column::fixed("Size", 80.0).sortable().right_aligned(),
        Column::stretch("Kind", 1.0),
    ]
}

/// A table of `count` rows over a state, recording the rows built.
fn test_table(
    state: &TableHandle,
    count: usize,
    built: &Rc<RefCell<Vec<usize>>>,
) -> impl Element<Msg> + use<> {
    let built = built.clone();
    table::<Msg>(
        FocusId::named("table"),
        state.clone(),
        test_columns(),
        count,
        20.0,
        move |index| {
            built.borrow_mut().push(index);
            let first: Box<dyn Element<Msg>> = Box::new(
                tree_row::<Msg>(0, format!("Item {index}"))
                    .cell()
                    .branch(false)
                    .on_toggle(move |open, _| Msg::Toggle(index, open)),
            );
            table_row([first, cell("12 KB"), cell("file")])
                .selected(index == 1)
                .on_click_with(move |event| Msg::Click(index, event.modifiers.0))
        },
    )
    .on_sort(Msg::Sort)
    .sorted(1, true)
}

/// Stretching columns share what the fixed ones leave, and overrides win.
#[test]
fn column_widths_resolve() {
    let columns = test_columns();
    let widths = resolve_widths(&columns, &[], 400.0);
    assert_eq!(widths.len(), 3);
    assert_eq!(widths[1], 80.0);
    assert!((widths[0] - 640.0 / 3.0).abs() < 0.01);
    assert!((widths[2] - 320.0 / 3.0).abs() < 0.01);
    let dragged = resolve_widths(&columns, &[Some(100.0), None, None], 400.0);
    assert_eq!(dragged[0], 100.0);
    assert_eq!(dragged[1], 80.0);
    assert_eq!(dragged[2], 220.0);
    let squeezed = resolve_widths(&columns, &[Some(10.0)], 400.0);
    assert_eq!(squeezed[0], 30.0);
    assert_eq!(resolve_widths(&columns, &[], 0.0)[0], 30.0);
}

/// A click on a sortable header sends its column; an unsortable one is silent.
#[test]
fn table_header_sorts() {
    let state = table_state();
    let built = Rc::new(RefCell::new(Vec::new()));
    let mut harness = Harness::new();
    harness.frame(|| test_table(&state, 10, &built));
    assert_eq!(harness.click(250.0, 12.0), vec![Msg::Sort(1)]);
    assert!(harness.click(50.0, 12.0).is_empty());
}

/// Dragging the edge of a header cell resizes its column.
#[test]
fn table_columns_resize() {
    let state = table_state();
    let built = Rc::new(RefCell::new(Vec::new()));
    let mut harness = Harness::new();
    harness.frame(|| test_table(&state, 10, &built));
    let before = state.borrow().widths()[0];
    assert!((before - 640.0 / 3.0).abs() < 0.01);
    let messages = harness.drag(
        Point::new(before, 12.0),
        Point::new(before + 40.0, 12.0),
        true,
    );
    assert!(messages.is_empty());
    harness.frame(|| test_table(&state, 10, &built));
    assert_eq!(state.borrow().widths()[0], (before + 40.0).round());
    state.borrow_mut().reset_widths();
    harness.frame(|| test_table(&state, 10, &built));
    assert!((state.borrow().widths()[0] - before).abs() < 0.01);
}

/// A table builds only the rows in sight, puts them under the header and
/// reports row clicks and tree arrows in cells.
#[test]
fn table_rows_are_virtual_and_clickable() {
    let state = table_state();
    let built = Rc::new(RefCell::new(Vec::new()));
    let mut harness = Harness::new();
    harness.frame(|| test_table(&state, 100_000, &built));
    {
        let rows = built.borrow();
        assert!(rows.len() <= 15, "{} rows built", rows.len());
        assert_eq!(rows.iter().copied().min(), Some(0));
    }
    assert_eq!(
        harness.click(100.0, 24.0 + 3.0 * 20.0 + 10.0),
        vec![Msg::Click(3, 0)]
    );
    assert_eq!(
        harness.click(6.0 + 4.0 + 8.0, 24.0 + 2.0 * 20.0 + 10.0),
        vec![Msg::Toggle(2, true)]
    );
}

/// The header stays while the rows scroll.
#[test]
fn table_header_is_sticky() {
    let state = table_state();
    let built = Rc::new(RefCell::new(Vec::new()));
    let mut harness = Harness::new();
    harness.frame(|| test_table(&state, 1000, &built));
    harness.move_to(100.0, 100.0);
    harness.send(Event {
        dy: -5.0,
        ..Event::of(EventKind::MouseWheel)
    });
    built.borrow_mut().clear();
    harness.frame(|| test_table(&state, 1000, &built));
    assert_eq!(built.borrow().iter().copied().min(), Some(10));
    assert_eq!(harness.click(250.0, 12.0), vec![Msg::Sort(1)]);
}

/// A property table gives the label column its share and lets values be
/// edited in place.
#[test]
fn property_table_layout_and_editing() {
    let state = drag_state();
    let value_bounds = bounds_cell();
    let second_bounds = bounds_cell();
    let build = |state: &DragHandle| {
        root(property_table([
            property_row(
                "Intensity",
                measured(
                    value_bounds.clone(),
                    drag_value::<Msg>(FocusId::named("p"), state.clone(), 1.0)
                        .speed(0.5)
                        .on_gesture(Msg::Edit),
                ),
            ),
            property_row(
                "Enabled",
                measured(
                    second_bounds.clone(),
                    check_row::<Msg>("", true).on_toggle(Msg::Flag),
                ),
            ),
            property_span(separator_text("Advanced")),
        ]))
    };
    let mut harness = Harness::new();
    harness.frame(|| build(&state));
    let first = value_bounds.get();
    assert_eq!(first.left(), (400.0_f32 * 0.38).floor() + 8.0);
    assert_eq!(first.right(), 400.0);
    assert_eq!(first.height(), 24.0);
    assert_eq!(second_bounds.get().top(), 26.0);
    let messages = harness.drag(Point::new(300.0, 12.0), Point::new(310.0, 12.0), true);
    assert_eq!(messages.first(), Some(&Msg::Edit(Gesture::Started)));
    assert_eq!(harness.click(300.0, 38.0), vec![Msg::Flag(false)]);
}

/// A log of numbered lines.
fn numbered() -> impl Fn(usize) -> LogLine {
    |index| {
        let line = LogLine::new(format!("line {index}"));
        if index % 2 == 1 {
            line.colored(Rgba::hex(0xD1544F))
        } else {
            line
        }
    }
}

/// A log view of `count` lines.
fn log_box(state: &LogHandle, count: usize, follow: bool) -> impl Element<Msg> + use<> {
    root(log_view(FocusId::named("log"), state.clone(), count, numbered()).follow(follow))
}

/// The view stays pinned to the bottom as lines arrive, until scrolled up.
#[test]
fn log_follows_the_bottom() {
    let state = log_state();
    let mut harness = Harness::new();
    harness.frame(|| log_box(&state, 1000, true));
    let scroll = state.borrow().scroll();
    let at_bottom = |scroll: &ScrollHandle| {
        let view = scroll.get();
        (view.offset.y - view.max_offset().y).abs() < 0.5 && view.max_offset().y > 0.0
    };
    assert!(at_bottom(&scroll));
    harness.frame(|| log_box(&state, 1200, true));
    assert!(at_bottom(&scroll));
    harness.move_to(100.0, 100.0);
    harness.send(Event {
        dy: 3.0,
        ..Event::of(EventKind::MouseWheel)
    });
    let held = scroll.get().offset.y;
    assert!(held < scroll.get().max_offset().y);
    harness.frame(|| log_box(&state, 1500, true));
    assert_eq!(scroll.get().offset.y, held);
    assert!(!at_bottom(&scroll));
    harness.send(Event {
        dy: -1000.0,
        ..Event::of(EventKind::MouseWheel)
    });
    harness.frame(|| log_box(&state, 1500, true));
    harness.frame(|| log_box(&state, 1600, true));
    assert!(at_bottom(&scroll));
}

/// Dragging selects by character across lines and Ctrl+C copies it.
#[test]
fn log_selection_and_copy() {
    let state = log_state();
    let mut harness = Harness::new();
    harness.frame(|| log_box(&state, 50, false));
    harness.drag(
        Point::new(6.0 + 14.0, 9.0),
        Point::new(390.0, 18.0 * 2.0 + 9.0),
        true,
    );
    let selection = state.borrow().selection();
    let Some((first, last)) = selection else {
        panic!("nothing selected");
    };
    assert_eq!(first.row, 0);
    assert!(first.column > 0 && first.column < 6);
    assert_eq!(last, TextPoint { row: 2, column: 6 });
    harness.frame(|| log_box(&state, 50, false));
    harness.key(PhysicalKey::C, Modifiers::CONTROL);
    let copied = harness.gui.clipboard().text().unwrap_or_default();
    assert!(copied.ends_with("0\nline 1\nline 2"), "{copied:?}");
    assert!(copied.len() > "line 1\nline 2".len());
}

/// Ctrl+A selects everything, a click clears, and copying with no selection
/// copies the whole log.
#[test]
fn log_select_all_and_whole_copy() {
    let state = log_state();
    let mut harness = Harness::new();
    harness.frame(|| log_box(&state, 3, false));
    harness.click(100.0, 9.0);
    assert!(state.borrow().selection().is_none());
    harness.key(PhysicalKey::C, Modifiers::CONTROL);
    assert_eq!(
        harness.gui.clipboard().text().as_deref(),
        Some("line 0\nline 1\nline 2\n")
    );
    harness.key(PhysicalKey::A, Modifiers::CONTROL);
    assert_eq!(
        state.borrow().selection(),
        Some((
            TextPoint { row: 0, column: 0 },
            TextPoint { row: 2, column: 6 }
        ))
    );
    harness.key(PhysicalKey::C, Modifiers::CONTROL);
    assert_eq!(
        harness.gui.clipboard().text().as_deref(),
        Some("line 0\nline 1\nline 2")
    );
}

/// Double click selects the word under the pointer.
#[test]
fn log_double_click_selects_a_word() {
    let state = log_state();
    let mut harness = Harness::new();
    harness.frame(|| log_box(&state, 3, false));
    harness.click(6.0 + 6.0, 18.0 + 9.0);
    harness.advance(100);
    harness.click(6.0 + 6.0, 18.0 + 9.0);
    assert_eq!(
        state.borrow().selection(),
        Some((
            TextPoint { row: 1, column: 0 },
            TextPoint { row: 1, column: 4 }
        ))
    );
}

/// The copy text of a selection joins lines and clips the ends.
#[test]
fn copy_text_clips_the_ends() {
    let mut state = LogViewState::default();
    let lines = ["alpha", "beta", "gamma"];
    let line = |row: usize| lines[row].to_owned();
    assert_eq!(state.copy_text(3, &line), "alpha\nbeta\ngamma\n");
    state.select(
        TextPoint { row: 0, column: 2 },
        TextPoint { row: 2, column: 3 },
    );
    assert_eq!(state.copy_text(3, &line), "pha\nbeta\ngam");
    state.select(
        TextPoint { row: 0, column: 2 },
        TextPoint { row: 0, column: 2 },
    );
    assert_eq!(state.selection(), None);
}

/// A red colour editor 100 wide at the top of the window.
fn color_box(state: &ColorHandle, color: Rgba, alpha: bool) -> impl Element<Msg> + use<> {
    let mut edit = color_edit::<Msg>(FocusId::named("color"), state.clone(), color)
        .w(100.0)
        .on_gesture(Msg::Color);
    if alpha {
        edit = edit.with_alpha();
    }
    root(edit)
}

/// The colours of the `Changed` gestures among messages.
fn colors(messages: &[Msg]) -> Vec<Rgba> {
    messages
        .iter()
        .filter_map(|message| match message {
            Msg::Color(Gesture::Changed(color)) => Some(*color),
            _ => None,
        })
        .collect()
}

/// Whether two colours agree within a tolerance.
fn close(a: Rgba, b: Rgba) -> bool {
    (a.r - b.r).abs() < 0.02
        && (a.g - b.g).abs() < 0.02
        && (a.b - b.b).abs() < 0.02
        && (a.a - b.a).abs() < 0.02
}

/// Converting to hue, saturation and value and back gives the colour.
#[test]
fn hsv_round_trips() {
    for color in [
        Rgba::new(1.0, 0.0, 0.0, 1.0),
        Rgba::new(0.2, 0.6, 0.9, 0.5),
        Rgba::new(0.5, 0.5, 0.5, 1.0),
        Rgba::new(0.9, 0.9, 0.1, 1.0),
        Rgba::BLACK,
    ] {
        let (hue, saturation, value) = rgba_to_hsv(color);
        assert!(close(hsv_to_rgba(hue, saturation, value, color.a), color));
    }
    let (hue, _, _) = rgba_to_hsv(Rgba::new(0.0, 1.0, 0.0, 1.0));
    assert!((hue - 1.0 / 3.0).abs() < 1e-5);
}

/// Hex codes format with or without alpha and parse with or without the hash.
#[test]
fn hex_colors() {
    let color = Rgba::new(1.0, 0.5, 0.0, 0.2);
    assert_eq!(format_hex_color(color, false), "#FF8000");
    assert_eq!(format_hex_color(color, true), "#FF800033");
    let parsed = parse_hex_color("ff8000", 0.25);
    assert!(parsed.is_some_and(|parsed| close(parsed, Rgba::new(1.0, 0.502, 0.0, 0.25))));
    let with_alpha = parse_hex_color("#00FF0080", 1.0);
    assert!(with_alpha.is_some_and(|parsed| close(parsed, Rgba::new(0.0, 1.0, 0.0, 0.502))));
    assert_eq!(parse_hex_color("#12345", 1.0), None);
    assert_eq!(parse_hex_color("zzzzzz", 1.0), None);
}

/// A click on the swatch opens the picker; a click in the square is one
/// change to that saturation and value.
#[test]
fn color_picker_click_in_square() {
    let state = color_state();
    let red = Rgba::new(1.0, 0.0, 0.0, 1.0);
    let mut harness = Harness::new();
    harness.frame(|| color_box(&state, red, false));
    assert!(harness.click(50.0, 12.0).is_empty());
    assert!(state.borrow().is_open());
    harness.frame(|| color_box(&state, red, false));
    let messages = harness.click(97.0, 102.0);
    let picked = colors(&messages);
    assert_eq!(picked.len(), 1);
    assert!(
        close(picked[0], Rgba::new(0.5, 0.25, 0.25, 1.0)),
        "{picked:?}"
    );
}

/// Dragging in the square and on the hue bar are gestures.
#[test]
fn color_picker_drag_and_hue() {
    let state = color_state();
    let red = Rgba::new(1.0, 0.0, 0.0, 1.0);
    let mut harness = Harness::new();
    harness.frame(|| color_box(&state, red, false));
    harness.click(50.0, 12.0);
    harness.frame(|| color_box(&state, red, false));
    let messages = harness.drag(Point::new(40.0, 60.0), Point::new(150.0, 140.0), true);
    assert_eq!(messages.first(), Some(&Msg::Color(Gesture::Started)));
    assert_eq!(
        messages.last(),
        Some(&Msg::Color(Gesture::Ended { committed: true }))
    );
    assert!(colors(&messages).len() >= 2);
    harness.frame(|| color_box(&state, red, false));
    let hue = colors(&harness.click(198.0, 32.0 + 140.0 / 3.0));
    assert_eq!(hue.len(), 1);
    assert!(hue[0].b > 0.5 || hue[0].g > 0.5, "{:?}", hue[0]);
}

/// The alpha bar changes only the alpha.
#[test]
fn color_picker_alpha_bar() {
    let state = color_state();
    let red = Rgba::new(1.0, 0.0, 0.0, 1.0);
    let mut harness = Harness::new();
    harness.frame(|| color_box(&state, red, true));
    harness.click(50.0, 12.0);
    harness.frame(|| color_box(&state, red, true));
    let bar_y = 32.0 + 140.0 + 8.0 + 8.0;
    let picked = colors(&harness.click(12.0 + 190.0 * 0.25, bar_y));
    assert_eq!(picked.len(), 1);
    assert!(
        close(picked[0], Rgba::new(1.0, 0.0, 0.0, 0.25)),
        "{picked:?}"
    );
}

/// A typed hex code commits as one change.
#[test]
fn color_picker_hex_field() {
    let state = color_state();
    let red = Rgba::new(1.0, 0.0, 0.0, 1.0);
    let mut harness = Harness::new();
    harness.frame(|| color_box(&state, red, false));
    harness.click(50.0, 12.0);
    harness.frame(|| color_box(&state, red, false));
    harness.click(40.0, 180.0 + 12.0);
    harness.frame(|| color_box(&state, red, false));
    assert_eq!(
        harness.gui.focused(),
        Some(FocusId::named("color").indexed(3))
    );
    harness.typed("00ff00");
    harness.frame(|| color_box(&state, red, false));
    let messages = harness.key(PhysicalKey::Enter, 0);
    let picked = colors(&messages);
    assert_eq!(picked.len(), 1);
    assert!(
        close(picked[0], Rgba::new(0.0, 1.0, 0.0, 1.0)),
        "{picked:?}"
    );
}

/// A press outside the picker, or Escape, closes it; the swatch toggles it.
#[test]
fn color_picker_dismiss() {
    let state = color_state();
    let red = Rgba::new(1.0, 0.0, 0.0, 1.0);
    let mut harness = Harness::new();
    harness.frame(|| color_box(&state, red, false));
    harness.click(50.0, 12.0);
    harness.frame(|| color_box(&state, red, false));
    assert!(harness.click(350.0, 250.0).is_empty());
    assert!(!state.borrow().is_open());
    harness.frame(|| color_box(&state, red, false));
    harness.click(50.0, 12.0);
    harness.frame(|| color_box(&state, red, false));
    harness.key(PhysicalKey::Escape, 0);
    assert!(!state.borrow().is_open());
    harness.frame(|| color_box(&state, red, false));
    harness.click(50.0, 12.0);
    harness.frame(|| color_box(&state, red, false));
    harness.click(50.0, 12.0);
    assert!(!state.borrow().is_open());
}

/// A secondary click on a header's bar reaches its context hook.
#[test]
fn collapsing_header_context_hook() {
    let build = || {
        root(
            collapsing_header::<Msg>("Light", true)
                .on_secondary_click(Msg::Context(5))
                .body(text("Body")),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    harness.move_to(100.0, 12.0);
    let messages = harness.send(Event {
        x: 100.0,
        y: 12.0,
        pressed: true,
        button: MouseButton::Right,
        ..Event::of(EventKind::MouseButton)
    });
    assert_eq!(messages, vec![Msg::Context(5)]);
}
