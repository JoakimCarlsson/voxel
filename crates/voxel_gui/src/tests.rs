//! Tests of the toolkit as a whole: layout results, hit testing, focus, drags,
//! scrolling, popups, drag and drop, fields and the draw output, all through a
//! [`Gui`] with no window or device.

use std::time::Duration;

use voxel_window::{Event, EventKind};

use crate::*;

/// The messages the test trees send.
#[derive(Clone, Debug, PartialEq)]
enum Msg {
    /// A click on a named target.
    Click(&'static str),
    /// A secondary click on a named target.
    Secondary(&'static str),
    /// A double click on a named target.
    Double(&'static str),
    /// A drag step on a named target.
    Drag(&'static str, DragPhase),
    /// A dismissed popup.
    Dismiss,
    /// A shortcut.
    Shortcut(&'static str),
    /// A drop of a number on a named target.
    Drop(&'static str, u32),
    /// Hover changing on a named target.
    Hover(&'static str, bool),
    /// A field changed.
    Changed(String),
    /// A field committed.
    Committed(String),
    /// A checkbox toggled.
    Toggled(bool),
    /// Sizes after a split drag.
    Resized(usize),
    /// A file dropped.
    File(String),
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

    /// Presses or releases a button.
    fn button(&mut self, button: MouseButton, pressed: bool, x: f32, y: f32) -> Vec<Msg> {
        self.send(Event {
            x,
            y,
            button,
            pressed,
            ..Event::of(EventKind::MouseButton)
        })
    }

    /// Presses the primary button.
    fn press(&mut self, x: f32, y: f32) -> Vec<Msg> {
        self.button(MouseButton::Left, true, x, y)
    }

    /// Releases the primary button.
    fn release(&mut self, x: f32, y: f32) -> Vec<Msg> {
        self.button(MouseButton::Left, false, x, y)
    }

    /// Moves to a point and clicks it, collecting every message.
    fn click(&mut self, x: f32, y: f32) -> Vec<Msg> {
        let mut messages = self.move_to(x, y);
        messages.extend(self.press(x, y));
        messages.extend(self.release(x, y));
        messages
    }

    /// Turns the wheel by lines at the pointer.
    fn wheel(&mut self, dy: f32) -> Vec<Msg> {
        self.send(Event {
            dy,
            ..Event::of(EventKind::MouseWheel)
        })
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
}

/// A box of a fixed size painted a colour.
fn boxed(width: f32, height: f32) -> Div<Msg> {
    div().w(width).h(height).bg(Rgba::hex(0x336699))
}

/// A root that fills the window around `child`.
fn root(child: impl IntoElement<Msg>) -> Div<Msg> {
    v_flex().full().child(child)
}

/// A column stacks its children with the gap between them.
#[test]
fn column_stacks_with_gap() {
    let cells: Vec<Bounds> = (0..3).map(|_| bounds_cell()).collect();
    let mut harness = Harness::new();
    harness.frame(|| {
        root(v_flex().gap(4.0).p(10.0).children(
            cells.iter().enumerate().map(|(index, cell)| {
                measured(cell.clone(), boxed(50.0, 20.0 + index as f32 * 10.0))
            }),
        ))
    });
    assert_eq!(cells[0].get(), Rect::from_xywh(10.0, 10.0, 50.0, 20.0));
    assert_eq!(cells[1].get(), Rect::from_xywh(10.0, 34.0, 50.0, 30.0));
    assert_eq!(cells[2].get(), Rect::from_xywh(10.0, 68.0, 50.0, 40.0));
}

/// Children that grow split the leftover room by their shares.
#[test]
fn row_grow_splits_leftover() {
    let cells: Vec<Bounds> = (0..3).map(|_| bounds_cell()).collect();
    let mut harness = Harness::new();
    harness.frame(|| {
        root(h_flex().w(300.0).h(40.0).gap(5.0).children([
            measured(cells[0].clone(), div().w(50.0)),
            measured(cells[1].clone(), div().flex_grow(1.0)),
            measured(cells[2].clone(), div().flex_grow(2.0)),
        ]))
    });
    assert_eq!(cells[0].get().width(), 50.0);
    assert_eq!(cells[1].get().width(), 80.0);
    assert_eq!(cells[2].get().width(), 160.0);
    assert_eq!(cells[1].get().left(), 55.0);
    assert_eq!(cells[2].get().left(), 140.0);
    assert_eq!(cells[1].get().height(), 40.0);
}

/// A child with the Full length takes the room the others leave.
#[test]
fn full_length_fills_the_remainder() {
    let cell = bounds_cell();
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            v_flex()
                .h(200.0)
                .child(boxed(10.0, 50.0))
                .child(measured(cell.clone(), div().h_full())),
        )
    });
    assert_eq!(cell.get().height(), 150.0);
    assert_eq!(cell.get().top(), 50.0);
}

/// Alignment and justification place children on both axes.
#[test]
fn align_and_justify() {
    let cells: Vec<Bounds> = (0..2).map(|_| bounds_cell()).collect();
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            h_flex()
                .w(200.0)
                .h(100.0)
                .items_center()
                .justify_between()
                .children([
                    measured(cells[0].clone(), boxed(20.0, 20.0)),
                    measured(cells[1].clone(), boxed(30.0, 40.0)),
                ]),
        )
    });
    assert_eq!(cells[0].get(), Rect::from_xywh(0.0, 40.0, 20.0, 20.0));
    assert_eq!(cells[1].get(), Rect::from_xywh(170.0, 30.0, 30.0, 40.0));

    let end = bounds_cell();
    harness.frame(|| {
        root(
            v_flex()
                .w(100.0)
                .h(100.0)
                .items_end()
                .justify_end()
                .child(measured(end.clone(), boxed(10.0, 10.0))),
        )
    });
    assert_eq!(end.get(), Rect::from_xywh(90.0, 90.0, 10.0, 10.0));

    let center = bounds_cell();
    harness.frame(|| {
        root(
            h_flex()
                .w(100.0)
                .h(100.0)
                .justify_center()
                .items_start()
                .child(measured(center.clone(), boxed(20.0, 10.0))),
        )
    });
    assert_eq!(center.get(), Rect::from_xywh(40.0, 0.0, 20.0, 10.0));
}

/// Stretching fills the cross axis of auto-sized children only.
#[test]
fn stretch_fills_the_cross_axis() {
    let auto = bounds_cell();
    let fixed = bounds_cell();
    let mut harness = Harness::new();
    harness.frame(|| {
        root(v_flex().w(120.0).children([
            measured(auto.clone(), div().h(10.0)),
            measured(fixed.clone(), div().h(10.0).w(30.0)),
        ]))
    });
    assert_eq!(auto.get().width(), 120.0);
    assert_eq!(fixed.get().width(), 30.0);
}

/// Minimum and maximum lengths bound a child.
#[test]
fn min_and_max_bounds() {
    let wide = bounds_cell();
    let narrow = bounds_cell();
    let mut harness = Harness::new();
    harness.frame(|| {
        root(v_flex().children([
            measured(wide.clone(), div().w(500.0).max_w(120.0).h(10.0)),
            measured(narrow.clone(), div().w(5.0).min_w(40.0).h(10.0)),
        ]))
    });
    assert_eq!(wide.get().width(), 120.0);
    assert_eq!(narrow.get().width(), 40.0);
}

/// Padding insets the content, and an auto container wraps its children.
#[test]
fn auto_container_wraps_content_and_padding() {
    let cell = bounds_cell();
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            v_flex().items_start().child(measured(
                cell.clone(),
                v_flex()
                    .px(8.0)
                    .py(3.0)
                    .gap(2.0)
                    .children([boxed(40.0, 10.0), boxed(60.0, 10.0)]),
            )),
        )
    });
    assert_eq!(cell.get().size, Size::new(76.0, 28.0));
}

/// Children that do not fit shrink when they may, and others keep their length.
#[test]
fn shrink_gives_up_length() {
    let label = bounds_cell();
    let fixed = bounds_cell();
    let mut harness = Harness::new();
    harness.frame(|| {
        root(h_flex().w(100.0).items_center().children([
            measured(
                label.clone(),
                text("A rather long label that cannot fit").truncate(),
            ),
            measured(fixed.clone(), div().w(40.0).h(10.0)),
        ]))
    });
    assert!(
        label.get().width() <= 60.5 && label.get().width() > 30.0,
        "{:?}",
        label.get()
    );
    assert_eq!(fixed.get().width(), 40.0);
    assert!(label.get().right() <= fixed.get().left() + 0.01);
}

/// Text measures to its shaped size and wraps inside a narrow container.
#[test]
fn text_wraps_in_narrow_parent() {
    let cell = bounds_cell();
    let mut harness = Harness::new();
    harness.frame(|| {
        root(v_flex().w(80.0).items_start().child(measured(
            cell.clone(),
            text("one two three four five six seven eight").wrap(),
        )))
    });
    assert!(cell.get().width() <= 80.0);
    assert!(cell.get().height() >= 18.0 * 3.0, "{:?}", cell.get());
}

/// Overflow hidden clips painting and the regions of what is cut away.
#[test]
fn overflow_hidden_clips_regions() {
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            v_flex()
                .w(100.0)
                .h(50.0)
                .overflow_hidden()
                .child(boxed(100.0, 50.0))
                .child(div().w(100.0).h(40.0).on_click(Msg::Click("below"))),
        )
    });
    assert!(harness.click(50.0, 70.0).is_empty());
    assert!(!harness.gui.wants_pointer());
}

/// The later sibling is on top where two overlap.
#[test]
fn later_sibling_wins_the_hit() {
    let mut harness = Harness::new();
    let build = || {
        root(
            div()
                .w(100.0)
                .h(100.0)
                .on_click(Msg::Click("back"))
                .child(div().w(60.0).h(60.0).on_click(Msg::Click("front"))),
        )
    };
    harness.frame(build);
    assert_eq!(harness.click(30.0, 30.0), vec![Msg::Click("front")]);
    assert_eq!(harness.click(80.0, 80.0), vec![Msg::Click("back")]);
    assert!(harness.click(150.0, 150.0).is_empty());
}

/// A popup is over a later sibling that painted after it.
#[test]
fn popup_layer_beats_later_siblings() {
    let mut harness = Harness::new();
    let build = || {
        root(
            v_flex()
                .child(anchored(
                    boxed(100.0, 20.0),
                    Side::Below,
                    Some(popup(
                        Point::new(0.0, 0.0),
                        div().w(100.0).h(100.0).on_click(Msg::Click("popup")),
                    )),
                ))
                .child(div().w(100.0).h(200.0).on_click(Msg::Click("sibling"))),
        )
    };
    harness.frame(build);
    assert_eq!(harness.click(50.0, 50.0), vec![Msg::Click("popup")]);
}

/// A click needs the press and the release on the region.
#[test]
fn click_needs_press_and_release_inside() {
    let mut harness = Harness::new();
    harness.frame(|| root(boxed(50.0, 50.0).on_click(Msg::Click("a"))));
    assert_eq!(harness.click(10.0, 10.0), vec![Msg::Click("a")]);
    harness.move_to(10.0, 10.0);
    harness.press(10.0, 10.0);
    assert!(harness.release(100.0, 100.0).is_empty());
    harness.move_to(100.0, 100.0);
    harness.press(100.0, 100.0);
    assert!(harness.release(10.0, 10.0).is_empty());
}

/// Hover handlers fire on entering and leaving, ancestors included.
#[test]
fn hover_enters_and_leaves() {
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            div()
                .w(100.0)
                .h(100.0)
                .on_hover(|over| Msg::Hover("outer", over))
                .child(
                    div()
                        .w(30.0)
                        .h(30.0)
                        .on_hover(|over| Msg::Hover("inner", over)),
                ),
        )
    });
    assert_eq!(
        harness.move_to(10.0, 10.0),
        vec![Msg::Hover("outer", true), Msg::Hover("inner", true)]
    );
    assert_eq!(
        harness.move_to(50.0, 50.0),
        vec![Msg::Hover("inner", false)]
    );
    assert_eq!(
        harness.move_to(200.0, 200.0),
        vec![Msg::Hover("outer", false)]
    );
}

/// Hover styles apply to a hovered region and to its ancestors.
#[test]
fn hover_background_paints_after_the_pointer_arrives() {
    let mut harness = Harness::new();
    let build = || {
        root(
            div()
                .w(50.0)
                .h(50.0)
                .bg(Rgba::hex(0x000000))
                .hover_bg(Rgba::hex(0xFFFFFF)),
        )
    };
    harness.frame(build);
    let rest = harness.gui.draw_output().vertices[0].color;
    harness.move_to(10.0, 10.0);
    assert!(harness.gui.needs_redraw());
    harness.frame(build);
    let hovered = harness.gui.draw_output().vertices[0].color;
    assert_ne!(rest, hovered);
    assert_eq!(hovered, Rgba::hex(0xFFFFFF).pack());
}

/// A press and release on the secondary button sends on the press.
#[test]
fn secondary_click_sends_on_press() {
    let mut harness = Harness::new();
    harness.frame(|| root(boxed(50.0, 50.0).on_secondary_click(Msg::Secondary("a"))));
    harness.move_to(10.0, 10.0);
    assert_eq!(
        harness.button(MouseButton::Right, true, 10.0, 10.0),
        vec![Msg::Secondary("a")]
    );
    assert!(
        harness
            .button(MouseButton::Right, false, 10.0, 10.0)
            .is_empty()
    );
}

/// Two quick presses close together are a double click, slow ones are not.
#[test]
fn double_click_timing() {
    let mut harness = Harness::new();
    harness.frame(|| root(boxed(50.0, 50.0).on_double_click(Msg::Double("a"))));
    harness.move_to(10.0, 10.0);
    assert!(harness.press(10.0, 10.0).is_empty());
    harness.release(10.0, 10.0);
    harness.advance(200);
    assert_eq!(harness.press(10.0, 10.0), vec![Msg::Double("a")]);
    harness.release(10.0, 10.0);
    harness.advance(2000);
    assert!(harness.press(10.0, 10.0).is_empty());
}

/// A drag starts past the threshold, moves, ends, and is not a click.
#[test]
fn drag_phases() {
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            boxed(100.0, 100.0)
                .on_click(Msg::Click("a"))
                .on_drag(|event| Msg::Drag("a", event.phase)),
        )
    });
    harness.move_to(10.0, 10.0);
    assert!(harness.press(10.0, 10.0).is_empty());
    assert!(harness.move_to(12.0, 10.0).is_empty());
    assert_eq!(
        harness.move_to(30.0, 10.0),
        vec![Msg::Drag("a", DragPhase::Start)]
    );
    assert_eq!(
        harness.move_to(40.0, 12.0),
        vec![Msg::Drag("a", DragPhase::Move)]
    );
    assert_eq!(
        harness.release(40.0, 12.0),
        vec![Msg::Drag("a", DragPhase::End)]
    );
}

/// A drag follows the pointer outside its region, and an unmoved press clicks.
#[test]
fn drag_is_captured_and_unmoved_press_clicks() {
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            boxed(100.0, 100.0)
                .on_click(Msg::Click("a"))
                .on_drag(|event| Msg::Drag("a", event.phase)),
        )
    });
    harness.move_to(10.0, 10.0);
    harness.press(10.0, 10.0);
    assert_eq!(
        harness.move_to(300.0, 250.0),
        vec![Msg::Drag("a", DragPhase::Start)]
    );
    assert_eq!(
        harness.release(300.0, 250.0),
        vec![Msg::Drag("a", DragPhase::End)]
    );
    assert_eq!(harness.click(10.0, 10.0), vec![Msg::Click("a")]);
}

/// A drag with a zero threshold starts at the press and reports its offsets.
#[test]
fn zero_threshold_drag_starts_at_press() {
    let mut harness = Harness::new();
    harness.frame(|| {
        root(boxed(100.0, 100.0).drag_threshold(0.0).on_drag(|event| {
            Msg::Drag(
                if event.total().x > 10.0 {
                    "far"
                } else {
                    "near"
                },
                event.phase,
            )
        }))
    });
    harness.move_to(10.0, 10.0);
    assert_eq!(
        harness.press(10.0, 10.0),
        vec![Msg::Drag("near", DragPhase::Start)]
    );
    assert_eq!(
        harness.move_to(40.0, 10.0),
        vec![Msg::Drag("far", DragPhase::Move)]
    );
    assert_eq!(
        harness.release(40.0, 10.0),
        vec![Msg::Drag("far", DragPhase::End)]
    );
}

/// Losing the window's focus cancels a drag.
#[test]
fn focus_loss_cancels_the_drag() {
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            boxed(100.0, 100.0)
                .drag_threshold(0.0)
                .on_drag(|event| Msg::Drag("a", event.phase)),
        )
    });
    harness.move_to(10.0, 10.0);
    harness.press(10.0, 10.0);
    let cancelled = harness.send(Event::of(EventKind::FocusLost));
    assert_eq!(cancelled, vec![Msg::Drag("a", DragPhase::Cancel)]);
    assert!(harness.release(10.0, 10.0).is_empty());
}

/// Tab walks the focusable regions in paint order and wraps; Shift+Tab goes back.
#[test]
fn tab_traversal() {
    let ids = [
        FocusId::named("a"),
        FocusId::named("b"),
        FocusId::named("c"),
    ];
    let mut harness = Harness::new();
    harness
        .frame(|| root(v_flex().children(ids.iter().map(|id| boxed(40.0, 20.0).focusable(*id)))));
    assert_eq!(harness.gui.focused(), None);
    harness.key(PhysicalKey::Tab, 0);
    assert_eq!(harness.gui.focused(), Some(ids[0]));
    harness.key(PhysicalKey::Tab, 0);
    harness.key(PhysicalKey::Tab, 0);
    assert_eq!(harness.gui.focused(), Some(ids[2]));
    harness.key(PhysicalKey::Tab, 0);
    assert_eq!(harness.gui.focused(), Some(ids[0]));
    harness.key(PhysicalKey::Tab, Modifiers::SHIFT);
    assert_eq!(harness.gui.focused(), Some(ids[2]));
}

/// Focus survives a rebuild and is dropped when its element is gone.
#[test]
fn focus_survives_rebuilds() {
    let id = FocusId::named("kept");
    let mut harness = Harness::new();
    harness.frame(|| root(boxed(40.0, 20.0).focusable(id)));
    harness.key(PhysicalKey::Tab, 0);
    harness.frame(|| {
        root(
            v_flex()
                .child(boxed(10.0, 10.0))
                .child(boxed(40.0, 20.0).focusable(id)),
        )
    });
    assert_eq!(harness.gui.focused(), Some(id));
    harness.frame(|| root(boxed(40.0, 20.0)));
    assert_eq!(harness.gui.focused(), None);
}

/// Clicking focuses the focusable region under the pointer and an empty click blurs.
#[test]
fn click_moves_focus() {
    let (a, b) = (FocusId::named("a"), FocusId::named("b"));
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            h_flex()
                .child(boxed(50.0, 50.0).focusable(a))
                .child(boxed(50.0, 50.0).focusable(b)),
        )
    });
    harness.click(10.0, 10.0);
    assert_eq!(harness.gui.focused(), Some(a));
    harness.click(60.0, 10.0);
    assert_eq!(harness.gui.focused(), Some(b));
    harness.click(300.0, 250.0);
    assert_eq!(harness.gui.focused(), None);
}

/// Focus changes are reported to the elements that lost and gained it.
#[test]
fn focus_change_handlers() {
    let (a, b) = (FocusId::named("a"), FocusId::named("b"));
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            h_flex()
                .child(
                    boxed(50.0, 50.0)
                        .focusable(a)
                        .on_focus_change(|gained| Msg::Hover("a", gained)),
                )
                .child(
                    boxed(50.0, 50.0)
                        .focusable(b)
                        .on_focus_change(|gained| Msg::Hover("b", gained)),
                ),
        )
    });
    let first = harness.click(10.0, 10.0);
    assert!(first.contains(&Msg::Hover("a", true)));
    let second = harness.click(60.0, 10.0);
    assert_eq!(
        second
            .iter()
            .filter(|message| matches!(message, Msg::Hover(..)))
            .cloned()
            .collect::<Vec<_>>(),
        vec![Msg::Hover("a", false), Msg::Hover("b", true)]
    );
}

/// Enter and Space click the focused region.
#[test]
fn enter_activates_the_focused_region() {
    let id = FocusId::named("go");
    let mut harness = Harness::new();
    harness.frame(|| root(boxed(40.0, 20.0).focusable(id).on_click(Msg::Click("go"))));
    harness.key(PhysicalKey::Tab, 0);
    assert_eq!(harness.key(PhysicalKey::Enter, 0), vec![Msg::Click("go")]);
    assert_eq!(harness.key(PhysicalKey::Space, 0), vec![Msg::Click("go")]);
}

/// Autofocus takes focus when the element first appears, only once.
#[test]
fn autofocus_on_first_frame() {
    let id = FocusId::named("rename");
    let mut harness = Harness::new();
    harness.frame(|| root(div().w(10.0).h(10.0)));
    assert_eq!(harness.gui.focused(), None);
    harness.frame(|| root(boxed(40.0, 20.0).focusable(id).autofocus()));
    assert_eq!(harness.gui.focused(), Some(id));
    harness.gui.blur();
    harness.frame(|| root(boxed(40.0, 20.0).focusable(id).autofocus()));
    assert_eq!(harness.gui.focused(), None);
}

/// A focus request for an element that appears later is honoured.
#[test]
fn focus_request_waits_for_the_element() {
    let id = FocusId::named("later");
    let mut harness = Harness::new();
    harness.frame(|| root(div().w(10.0).h(10.0)));
    harness.gui.focus(id);
    harness.frame(|| root(div().w(10.0).h(10.0)));
    harness.frame(|| root(boxed(40.0, 20.0).focusable(id)));
    assert_eq!(harness.gui.focused(), Some(id));
}

/// The focused key sink sees keys first, shortcuts second, and plain
/// shortcuts do not fire while a text sink has focus.
#[test]
fn key_routing_order() {
    let id = FocusId::named("sink");
    let mut harness = Harness::new();
    harness.gui.set_shortcuts(vec![
        Shortcut::new(0, PhysicalKey::W, Msg::Shortcut("w")),
        Shortcut::new(Modifiers::CONTROL, PhysicalKey::S, Msg::Shortcut("save")),
        Shortcut::new(0, PhysicalKey::Delete, Msg::Shortcut("delete")),
    ]);
    harness.frame(|| root(div().w(40.0).h(20.0)));
    assert_eq!(harness.key(PhysicalKey::W, 0), vec![Msg::Shortcut("w")]);
    assert_eq!(
        harness.key(PhysicalKey::S, Modifiers::CONTROL),
        vec![Msg::Shortcut("save")]
    );
    assert!(harness.key(PhysicalKey::S, 0).is_empty());

    harness.frame(|| {
        root(
            boxed(40.0, 20.0)
                .focusable(id)
                .on_text(|_| Response::Consumed)
                .on_key(|key| {
                    if key.key == PhysicalKey::Delete {
                        Response::Message(Msg::Click("sink-delete"))
                    } else {
                        Response::Ignored
                    }
                }),
        )
    });
    harness.key(PhysicalKey::Tab, 0);
    assert!(harness.gui.wants_keyboard());
    assert!(harness.key(PhysicalKey::W, 0).is_empty());
    assert_eq!(
        harness.key(PhysicalKey::S, Modifiers::CONTROL),
        vec![Msg::Shortcut("save")]
    );
    assert_eq!(
        harness.key(PhysicalKey::Delete, 0),
        vec![Msg::Click("sink-delete")]
    );
}

/// Typed text goes to the focused text sink, without control characters.
#[test]
fn text_goes_to_the_focused_sink() {
    let id = FocusId::named("sink");
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            boxed(40.0, 20.0)
                .focusable(id)
                .on_text(|text| Response::Message(Msg::Changed(text.to_owned()))),
        )
    });
    assert!(harness.typed("x").is_empty());
    harness.key(PhysicalKey::Tab, 0);
    assert_eq!(harness.typed("ab\n"), vec![Msg::Changed("ab".to_owned())]);
    assert!(harness.typed("\r").is_empty());
}

/// Builds nested scroll areas for the routing tests.
fn nested_scrolls(outer: &ScrollHandle, inner: &ScrollHandle) -> Div<Msg> {
    root(scroll_area(
        outer.clone(),
        v_flex()
            .child(boxed(300.0, 100.0))
            .child(
                scroll_area(inner.clone(), v_flex().child(boxed(300.0, 600.0)))
                    .h(150.0)
                    .flex_grow(0.0),
            )
            .child(boxed(300.0, 800.0)),
    ))
}

/// The wheel moves the deepest scroll area that can still move, then its parent.
#[test]
fn wheel_goes_to_the_deepest_scrollable() {
    let outer = scroll_state();
    let inner = scroll_state();
    let mut harness = Harness::new();
    harness.frame(|| nested_scrolls(&outer, &inner));
    harness.move_to(50.0, 150.0);
    harness.wheel(-1.0);
    assert_eq!(inner.get().offset.y, 40.0);
    assert_eq!(outer.get().offset.y, 0.0);
    harness.wheel(-100.0);
    harness.frame(|| nested_scrolls(&outer, &inner));
    assert_eq!(inner.get().offset.y, inner.get().max_offset().y);
    assert_eq!(outer.get().offset.y, 0.0);
    harness.wheel(-1.0);
    assert_eq!(outer.get().offset.y, 40.0);
    harness.move_to(50.0, 50.0);
    harness.wheel(-1.0);
    assert_eq!(outer.get().offset.y, 80.0);
    assert_eq!(inner.get().offset.y, inner.get().max_offset().y);
    harness.wheel(1.0);
    assert_eq!(outer.get().offset.y, 40.0);
}

/// A scroll area clamps its offset against the content it measured.
#[test]
fn scroll_extents_come_from_layout() {
    let state = scroll_state();
    let mut harness = Harness::new();
    harness.frame(|| {
        root(scroll_area(
            state.clone(),
            v_flex().child(boxed(100.0, 1000.0)),
        ))
    });
    let measured = state.get();
    assert_eq!(measured.viewport, WINDOW);
    assert_eq!(measured.content.height, 1000.0);
    assert_eq!(measured.max_offset().y, 700.0);
    state.set(ScrollState {
        offset: Point::new(0.0, 5000.0),
        ..measured
    });
    harness.frame(|| {
        root(scroll_area(
            state.clone(),
            v_flex().child(boxed(100.0, 1000.0)),
        ))
    });
    assert_eq!(state.get().offset.y, 700.0);
}

/// Content scrolled out of the area is not clickable, and scrolled content moves.
#[test]
fn scrolled_out_regions_do_not_hit() {
    let state = scroll_state();
    let build = || {
        root(
            v_flex()
                .child(boxed(400.0, 40.0).on_click(Msg::Click("bar")))
                .child(scroll_area(
                    state.clone(),
                    v_flex()
                        .child(boxed(400.0, 60.0).on_click(Msg::Click("row0")))
                        .child(boxed(400.0, 600.0).on_click(Msg::Click("rest"))),
                )),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    assert_eq!(harness.click(10.0, 50.0), vec![Msg::Click("row0")]);
    harness.move_to(10.0, 100.0);
    harness.wheel(-1.0);
    harness.frame(build);
    assert_eq!(harness.click(10.0, 41.0), vec![Msg::Click("row0")]);
    harness.move_to(10.0, 100.0);
    harness.wheel(-2.0);
    harness.frame(build);
    assert_eq!(harness.click(10.0, 41.0), vec![Msg::Click("rest")]);
    assert_eq!(harness.click(10.0, 20.0), vec![Msg::Click("bar")]);
}

/// A popup over a scroll area keeps the wheel from reaching it.
#[test]
fn popup_blocks_the_wheel() {
    let state = scroll_state();
    let build = || {
        root(
            v_flex()
                .child(scroll_area(
                    state.clone(),
                    v_flex().child(boxed(400.0, 2000.0)),
                ))
                .child(popup(
                    Point::new(100.0, 100.0),
                    div().w(100.0).h(100.0).bg(Rgba::WHITE),
                )),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    harness.move_to(150.0, 150.0);
    harness.wheel(-1.0);
    assert_eq!(state.get().offset.y, 0.0);
    harness.move_to(20.0, 20.0);
    harness.wheel(-1.0);
    assert_eq!(state.get().offset.y, 40.0);
}

/// A horizontal scroll area scrolls with the horizontal wheel and ignores vertical.
#[test]
fn horizontal_scroll_area() {
    let state = scroll_state();
    let mut harness = Harness::new();
    harness.frame(|| {
        root(scroll_area(state.clone(), h_flex().child(boxed(2000.0, 20.0))).horizontal())
    });
    harness.move_to(50.0, 10.0);
    harness.wheel(-1.0);
    assert_eq!(state.get().offset.x, 0.0);
    harness.send(Event {
        dx: -1.0,
        ..Event::of(EventKind::MouseWheel)
    });
    assert_eq!(state.get().offset.x, 40.0);
    assert_eq!(state.get().content.width, 2000.0);
}

/// Dragging the scrollbar thumb scrolls the content.
#[test]
fn scrollbar_thumb_drag() {
    let state = scroll_state();
    let build = || {
        root(scroll_area(
            state.clone(),
            v_flex().child(boxed(100.0, 900.0)),
        ))
    };
    let mut harness = Harness::new();
    harness.frame(build);
    let thumb_x = WINDOW.width - 5.0;
    harness.move_to(thumb_x, 10.0);
    harness.press(thumb_x, 10.0);
    harness.move_to(thumb_x, 110.0);
    harness.release(thumb_x, 110.0);
    let moved = state.get().offset.y;
    assert!(moved > 150.0 && moved < 450.0, "{moved}");
    harness.frame(build);
    harness.click(thumb_x, 295.0);
    assert!(state.get().offset.y > moved);
}

/// Dragging a sash resizes the neighbouring pane and the sizes persist.
#[test]
fn split_drag_persists_sizes() {
    let sizes = split_state(vec![PaneSize::Px(100.0), PaneSize::Weight(1.0)]);
    let left = bounds_cell();
    let right = bounds_cell();
    let build = || {
        root(
            split(Axis::Horizontal, sizes.clone())
                .pane(40.0, measured(left.clone(), div().full()))
                .pane(40.0, measured(right.clone(), div().full()))
                .on_resize(|sizes| Msg::Resized(sizes.len())),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    assert_eq!(left.get().width(), 100.0);
    assert_eq!(right.get().left(), 101.0);
    assert_eq!(right.get().width(), 299.0);
    harness.move_to(100.5, 50.0);
    assert_eq!(harness.gui.cursor(), CursorShape::ResizeHorizontal);
    harness.press(100.5, 50.0);
    harness.move_to(180.5, 50.0);
    let end = harness.release(180.5, 50.0);
    assert_eq!(end, vec![Msg::Resized(2)]);
    harness.frame(build);
    assert_eq!(left.get().width(), 180.0);
    assert_eq!(right.get().width(), 219.0);
    harness.press(180.5, 50.0);
    harness.move_to(-300.0, 50.0);
    harness.release(-300.0, 50.0);
    harness.frame(build);
    assert_eq!(left.get().width(), 40.0);
}

/// Pressing outside a popup dismisses it and swallows the press.
#[test]
fn popup_outside_press_dismisses() {
    let build = || {
        root(
            v_flex()
                .child(boxed(400.0, 300.0).on_click(Msg::Click("page")))
                .child(
                    popup(
                        Point::new(100.0, 100.0),
                        div().w(80.0).h(80.0).on_click(Msg::Click("inside")),
                    )
                    .on_dismiss(Msg::Dismiss),
                ),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    assert_eq!(harness.click(120.0, 120.0), vec![Msg::Click("inside")]);
    harness.move_to(10.0, 10.0);
    assert_eq!(harness.press(10.0, 10.0), vec![Msg::Dismiss]);
    assert!(harness.gui.last_event_consumed());
    assert!(harness.release(10.0, 10.0).is_empty());
}

/// Escape dismisses the topmost dismissable popup, and a press in the
/// ignored area does not.
#[test]
fn popup_escape_and_ignored_area() {
    let build = || {
        root(
            v_flex()
                .child(boxed(400.0, 300.0).on_click(Msg::Click("anchor")))
                .child(
                    popup(Point::new(100.0, 100.0), div().w(80.0).h(80.0))
                        .on_dismiss(Msg::Dismiss)
                        .ignore_press_in(Rect::from_xywh(0.0, 0.0, 50.0, 50.0)),
                ),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    assert_eq!(harness.click(10.0, 10.0), vec![Msg::Click("anchor")]);
    assert_eq!(harness.key(PhysicalKey::Escape, 0), vec![Msg::Dismiss]);
}

/// Nested popups dismiss one at a time from the top.
#[test]
fn nested_popups_dismiss_topmost() {
    #[derive(Clone, Debug, PartialEq)]
    enum Nested {
        /// The outer popup dismissed.
        Outer,
        /// The inner popup dismissed.
        Inner,
    }
    let mut harness: Gui<Nested> = Gui::new(Theme::default());
    let tree = || {
        v_flex().full().child(
            popup(
                Point::new(10.0, 10.0),
                v_flex().w(200.0).h(200.0).child(
                    popup(Point::new(50.0, 50.0), div().w(40.0).h(40.0)).on_dismiss(Nested::Inner),
                ),
            )
            .on_dismiss(Nested::Outer),
        )
    };
    harness.frame(WINDOW, 1.0, |_| tree());
    let press = Event {
        x: 150.0,
        y: 150.0,
        pressed: true,
        ..Event::of(EventKind::MouseButton)
    };
    assert_eq!(harness.event(&press), vec![Nested::Inner]);
    let outside = Event {
        x: 350.0,
        y: 250.0,
        ..press
    };
    assert_eq!(harness.event(&outside), vec![Nested::Inner]);
    let escape = Event {
        key: PhysicalKey::Escape,
        ..Event::of(EventKind::Key)
    };
    let escape = Event {
        pressed: true,
        ..escape
    };
    assert_eq!(harness.event(&escape), vec![Nested::Inner]);
}

/// A modal popup keeps the pointer from regions under it.
#[test]
fn modal_blocks_regions_below() {
    let build = || {
        root(
            v_flex()
                .child(boxed(400.0, 300.0).on_click(Msg::Click("page")))
                .child(
                    popup(Point::new(100.0, 100.0), div().w(50.0).h(50.0))
                        .modal()
                        .scrim(Rgba::BLACK.alpha(0.5)),
                ),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    assert!(harness.click(10.0, 10.0).is_empty());
    assert!(harness.gui.wants_pointer());
}

/// A tooltip shows after the delay, hides on movement away, and is
/// reported as an overlay.
#[test]
fn tooltip_after_delay() {
    let build = || root(boxed(100.0, 50.0).tooltip("Hello tooltip"));
    let mut harness = Harness::new();
    harness.frame(build);
    let bare = harness.gui.draw_output().vertices.len();
    harness.move_to(10.0, 10.0);
    assert_eq!(harness.gui.next_wake(), Some(Duration::from_millis(500)));
    harness.advance(499);
    harness.frame(build);
    assert_eq!(harness.gui.draw_output().vertices.len(), bare);
    assert!(harness.gui.overlay_rects().is_empty());
    harness.advance(2);
    harness.frame(build);
    assert!(harness.gui.draw_output().vertices.len() > bare + 20);
    assert_eq!(harness.gui.overlay_rects().len(), 1);
    assert_eq!(harness.gui.next_wake(), None);
    harness.move_to(300.0, 250.0);
    harness.frame(build);
    assert_eq!(harness.gui.draw_output().vertices.len(), bare);
}

/// A payload dropped on an accepting target sends the drop; rejecting
/// targets and Escape do not.
#[test]
fn drag_and_drop() {
    let build = || {
        root(
            h_flex()
                .child(
                    boxed(100.0, 100.0)
                        .drag_source(7_u32, Ghost::label("seven").with_icon(icons::FILE)),
                )
                .child(
                    boxed(100.0, 100.0).drop_target::<u32>(|n| *n > 5, |n, _| Msg::Drop("big", *n)),
                )
                .child(
                    boxed(100.0, 100.0)
                        .drop_target::<u32>(|n| *n > 50, |n, _| Msg::Drop("huge", *n)),
                )
                .child(
                    boxed(100.0, 100.0)
                        .drop_target::<String>(|_| true, |_, _| Msg::Drop("string", 0)),
                ),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    let bare = harness.gui.draw_output().vertices.len();
    harness.move_to(50.0, 50.0);
    harness.press(50.0, 50.0);
    harness.move_to(80.0, 50.0);
    assert_eq!(harness.gui.carried::<u32>(), Some(&7));
    assert_eq!(harness.gui.carried::<String>(), None);
    harness.move_to(150.0, 50.0);
    assert_eq!(harness.gui.cursor(), CursorShape::Hand);
    harness.frame(build);
    assert!(harness.gui.draw_output().vertices.len() > bare);
    assert_eq!(harness.gui.overlay_rects().len(), 1);
    assert_eq!(harness.release(150.0, 50.0), vec![Msg::Drop("big", 7)]);
    assert!(harness.gui.carried::<u32>().is_none());

    harness.move_to(50.0, 50.0);
    harness.press(50.0, 50.0);
    harness.move_to(250.0, 50.0);
    assert_eq!(harness.gui.cursor(), CursorShape::Arrow);
    assert!(harness.release(250.0, 50.0).is_empty());
    assert!(harness.click(50.0, 50.0).is_empty());

    harness.press(50.0, 50.0);
    harness.move_to(150.0, 50.0);
    harness.key(PhysicalKey::Escape, 0);
    assert!(harness.gui.carried::<u32>().is_none());
    assert!(harness.release(150.0, 50.0).is_empty());
}

/// Files dropped on the window go to the region under them.
#[test]
fn file_drop_routing() {
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            h_flex()
                .child(boxed(100.0, 100.0).on_file_drop(|file| Msg::File(file.path.clone())))
                .child(boxed(100.0, 100.0)),
        )
    });
    let dropped = Event {
        x: 50.0,
        y: 50.0,
        text: "/tmp/a.vox".to_owned(),
        ..Event::of(EventKind::FileDropped)
    };
    assert_eq!(
        harness.send(dropped.clone()),
        vec![Msg::File("/tmp/a.vox".to_owned())]
    );
    assert!(
        harness
            .send(Event {
                x: 150.0,
                ..dropped
            })
            .is_empty()
    );
}

/// Cursor shapes come from the region under the pointer.
#[test]
fn cursor_requests() {
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            h_flex()
                .child(boxed(50.0, 50.0).cursor(CursorShape::Hand))
                .child(boxed(50.0, 50.0).cursor(CursorShape::TextInput)),
        )
    });
    harness.move_to(10.0, 10.0);
    assert_eq!(harness.gui.cursor(), CursorShape::Hand);
    harness.move_to(60.0, 10.0);
    assert_eq!(harness.gui.cursor(), CursorShape::TextInput);
    harness.move_to(300.0, 200.0);
    assert_eq!(harness.gui.cursor(), CursorShape::Arrow);
}

/// Blocking regions claim the pointer and free areas pass through.
#[test]
fn pointer_flags() {
    let mut harness = Harness::new();
    harness.frame(|| root(h_flex().child(boxed(100.0, 300.0).block_pointer())));
    harness.move_to(50.0, 50.0);
    assert!(harness.gui.wants_pointer());
    harness.move_to(200.0, 50.0);
    assert!(!harness.gui.wants_pointer());
    assert!(!harness.gui.wants_keyboard());
}

/// Popups come after the base content in the draw output whatever their
/// place in the tree.
#[test]
fn draw_output_orders_layers() {
    let first = Rgba::hex(0x112233);
    let second = Rgba::hex(0x445566);
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            v_flex()
                .child(popup(
                    Point::new(10.0, 10.0),
                    div().w(20.0).h(20.0).bg(first),
                ))
                .child(div().w(50.0).h(50.0).bg(second)),
        )
    });
    let colors: Vec<u32> = harness
        .gui
        .draw_output()
        .vertices
        .iter()
        .map(|vertex| vertex.color)
        .collect();
    let base = colors.iter().position(|color| *color == second.pack());
    let over = colors.iter().position(|color| *color == first.pack());
    assert!(base.is_some() && over.is_some());
    assert!(base < over);
}

/// The scale factor multiplies vertices, not layout or hit testing.
#[test]
fn scale_applies_to_vertices_only() {
    let cell = bounds_cell();
    let mut gui: Gui<Msg> = Gui::new(Theme::default());
    gui.frame(WINDOW, 2.0, |_| {
        root(measured(
            cell.clone(),
            div()
                .w(50.0)
                .h(20.0)
                .bg(Rgba::WHITE)
                .on_click(Msg::Click("a")),
        ))
    });
    assert_eq!(cell.get().size, Size::new(50.0, 20.0));
    let vertices = &gui.draw_output().vertices;
    assert_eq!(vertices[2].position, [100.0, 40.0]);
    let click = Event {
        x: 40.0,
        y: 10.0,
        pressed: true,
        ..Event::of(EventKind::MouseButton)
    };
    gui.event(&click);
    let release = Event {
        pressed: false,
        ..click
    };
    assert_eq!(gui.event(&release), vec![Msg::Click("a")]);
}

/// The draw output's vertices have the renderer's layout.
#[test]
fn vertices_cast_to_the_renderer_layout() {
    assert_eq!(
        std::mem::size_of::<voxel_ui::drawlist::Vertex>(),
        std::mem::size_of::<voxel_render::UiVertex>()
    );
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            div()
                .w(50.0)
                .h(20.0)
                .bg(Rgba::WHITE)
                .rounded(3.0)
                .border(1.0, Rgba::BLACK),
        )
    });
    let output = harness.gui.draw_output();
    let bytes: &[u8] = output.vertex_bytes();
    let cast: &[voxel_render::UiVertex] = bytemuck::cast_slice(bytes);
    assert_eq!(cast.len(), output.vertices.len());
    assert_eq!(cast[0].radii, [3.0; 4]);
    assert_eq!(cast[0].border_color, Rgba::BLACK.pack());
    assert_eq!(cast[0].mode, voxel_render::ui_mode::ROUNDED_FILL);
}

/// Atlas updates are offered once per change.
#[test]
fn atlas_update_once() {
    let mut harness = Harness::new();
    harness.frame(|| root(text("Hello")));
    let update = harness.gui.take_atlas_update();
    assert!(
        update
            .is_some_and(|update| update.pixels.len() as u32 == update.extent * update.extent * 4)
    );
    assert!(harness.gui.take_atlas_update().is_none());
    harness.frame(|| root(text("Hello")));
    assert!(harness.gui.take_atlas_update().is_none());
    harness.frame(|| root(text("Hello, new glyphs")));
    assert!(harness.gui.take_atlas_update().is_some());
}

/// A button sends its message on a click, not when disabled.
#[test]
fn button_clicks() {
    let mut harness = Harness::new();
    let build = || {
        root(
            v_flex().items_start().children([
                button("Save").on_click(Msg::Click("save")).into_element(),
                button("Off")
                    .on_click(Msg::Click("off"))
                    .disabled(true)
                    .into_element(),
            ]),
        )
    };
    harness.frame(build);
    assert_eq!(harness.click(10.0, 10.0), vec![Msg::Click("save")]);
    assert!(harness.click(10.0, 40.0).is_empty());
}

/// A checkbox sends the opposite of its value.
#[test]
fn checkbox_toggles() {
    let mut harness = Harness::new();
    harness.frame(|| {
        root(
            v_flex()
                .items_start()
                .child(checkbox("Visible", true).on_toggle(Msg::Toggled)),
        )
    });
    assert_eq!(harness.click(7.0, 10.0), vec![Msg::Toggled(false)]);
}

/// Typing into a field edits its state and sends changes.
#[test]
fn field_typing_and_commit() {
    let state = field_state("", false);
    let id = FocusId::named("name");
    let build = || {
        root(
            v_flex().child(
                field(id, state.clone())
                    .on_change(|text| Msg::Changed(text.to_owned()))
                    .on_commit(|text| Msg::Committed(text.to_owned())),
            ),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    harness.click(20.0, 10.0);
    assert_eq!(harness.gui.focused(), Some(id));
    assert!(harness.gui.wants_keyboard());
    assert_eq!(harness.typed("ab"), vec![Msg::Changed("ab".to_owned())]);
    assert_eq!(harness.typed("c"), vec![Msg::Changed("abc".to_owned())]);
    assert_eq!(
        harness.key(PhysicalKey::Backspace, 0),
        vec![Msg::Changed("ab".to_owned())]
    );
    assert!(harness.key(PhysicalKey::Left, 0).is_empty());
    assert_eq!(state.borrow().edit.caret(), 1);
    assert_eq!(
        harness.key(PhysicalKey::Enter, 0),
        vec![Msg::Committed("ab".to_owned())]
    );
    assert_eq!(state.borrow().edit.text(), "ab");
    assert_eq!(
        harness.key(PhysicalKey::Z, Modifiers::CONTROL),
        vec![Msg::Changed("abc".to_owned())]
    );
}

/// A shortcut with a plain key does not fire while a field has focus.
#[test]
fn field_keeps_plain_keys_from_shortcuts() {
    let state = field_state("", false);
    let id = FocusId::named("name");
    let mut harness = Harness::new();
    harness
        .gui
        .set_shortcuts(vec![Shortcut::new(0, PhysicalKey::W, Msg::Shortcut("w"))]);
    harness.frame(|| root(field(id, state.clone())));
    harness.click(20.0, 10.0);
    assert!(harness.key(PhysicalKey::W, 0).is_empty());
    assert_eq!(harness.typed("w").len(), 0);
    assert_eq!(state.borrow().edit.text(), "w");
}

/// Clicking places the caret, double click selects a word and dragging selects a range.
#[test]
fn field_pointer_editing() {
    let state = field_state("hello world", false);
    let id = FocusId::named("name");
    let build = || root(v_flex().child(field(id, state.clone())));
    let mut harness = Harness::new();
    harness.frame(build);
    harness.click(300.0, 10.0);
    assert_eq!(state.borrow().edit.caret(), 11);
    harness.frame(build);
    harness.click(7.0, 10.0);
    assert_eq!(state.borrow().edit.caret(), 0);
    harness.frame(build);
    harness.move_to(80.0, 10.0);
    harness.press(80.0, 10.0);
    harness.release(80.0, 10.0);
    harness.advance(100);
    harness.press(80.0, 10.0);
    harness.release(80.0, 10.0);
    assert_eq!(state.borrow().edit.selected_text(), Some("world"));
    harness.advance(1000);
    harness.move_to(7.0, 10.0);
    harness.press(7.0, 10.0);
    harness.move_to(60.0, 10.0);
    harness.release(60.0, 10.0);
    let selected = state.borrow().edit.selected_text().map(str::to_owned);
    assert!(selected.is_some_and(|text| text.starts_with("hel") && text.len() >= 4));
}

/// Select-all-on-focus selects on the click that focuses and places the
/// caret on the next one.
#[test]
fn field_select_all_on_focus() {
    let state = field_state("value", false);
    let id = FocusId::named("name");
    let build = || root(v_flex().child(field(id, state.clone()).select_all_on_focus()));
    let mut harness = Harness::new();
    harness.frame(build);
    harness.click(20.0, 10.0);
    assert_eq!(state.borrow().edit.selected_text(), Some("value"));
    harness.frame(build);
    harness.advance(1000);
    harness.click(8.0, 10.0);
    assert!(state.borrow().edit.selection().is_none());
}

/// The focused field reports its caret area for the input method and wakes
/// for the blink.
#[test]
fn field_ime_area_and_blink() {
    let state = field_state("abc", false);
    let id = FocusId::named("name");
    let build = || root(v_flex().child(field(id, state.clone())));
    let mut harness = Harness::new();
    harness.frame(build);
    assert!(harness.gui.text_input_area().is_none());
    harness.click(20.0, 10.0);
    harness.frame(build);
    let area = harness.gui.text_input_area();
    assert!(area.is_some_and(|area| area.height() == 18.0 && area.left() > 6.0));
    assert_eq!(harness.gui.next_wake(), Some(Duration::from_millis(530)));
}

/// Pasting a long line scrolls the field to keep the caret visible.
#[test]
fn field_scrolls_to_the_caret() {
    let state = field_state("", false);
    let id = FocusId::named("name");
    let build = || root(v_flex().child(field(id, state.clone()).w(100.0)));
    let mut harness = Harness::new();
    harness.frame(build);
    harness.click(20.0, 10.0);
    harness.gui.clipboard().set_text(&"long text ".repeat(10));
    harness.key(PhysicalKey::V, Modifiers::CONTROL);
    harness.frame(build);
    assert!(state.borrow().scroll.x > 100.0);
    harness.key(PhysicalKey::Home, 0);
    harness.frame(build);
    assert_eq!(state.borrow().scroll.x, 0.0);
}

/// A multi-line field takes Enter as a newline and commits on Ctrl+Enter.
#[test]
fn multiline_field() {
    let state = field_state("one", true);
    let id = FocusId::named("notes");
    let build = || {
        root(
            v_flex().child(
                field(id, state.clone())
                    .rows(3)
                    .on_commit(|text| Msg::Committed(text.to_owned())),
            ),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    harness.click(20.0, 10.0);
    harness.key(PhysicalKey::End, Modifiers::CONTROL);
    harness.key(PhysicalKey::Enter, 0);
    harness.typed("two");
    assert_eq!(state.borrow().edit.text(), "one\ntwo");
    assert_eq!(
        harness.key(PhysicalKey::Enter, Modifiers::CONTROL),
        vec![Msg::Committed("one\ntwo".to_owned())]
    );
    harness.frame(build);
    harness.click(20.0, 10.0);
    assert!(state.borrow().edit.caret() <= 3);
}

/// Focus lost after a change commits once, and not without a change.
#[test]
fn field_commits_on_blur() {
    let state = field_state("a", false);
    let id = FocusId::named("name");
    let build = || {
        root(
            v_flex()
                .child(field(id, state.clone()).on_commit(|text| Msg::Committed(text.to_owned())))
                .child(boxed(100.0, 100.0)),
        )
    };
    let mut harness = Harness::new();
    harness.frame(build);
    harness.click(20.0, 10.0);
    assert!(harness.click(20.0, 100.0).is_empty());
    harness.frame(build);
    harness.click(20.0, 10.0);
    harness.typed("b");
    assert_eq!(
        harness.click(20.0, 100.0),
        vec![Msg::Committed("ab".to_owned())]
    );
}
