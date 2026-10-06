//! Tests of the window shell widgets (dock, tabs, menus, dialogs) through a
//! [`Gui`] with no window or device: layout results, tabs dragged and dropped,
//! sashes, menus driven by pointer and keyboard, popup placement and dialogs.

use std::time::Duration;

use voxel_window::{Event, EventKind};

use crate::*;

/// The messages the test trees send.
#[derive(Clone, Debug, PartialEq)]
enum Msg {
    /// A message of the dock.
    Dock(DockMsg),
    /// A chosen menu action.
    Action(&'static str),
    /// A menu dismissed.
    Closed,
    /// A tab selected.
    Select(usize),
    /// A tab closed.
    Close(usize),
    /// A tab moved from one place to another.
    Reorder(usize, usize),
    /// A dialog confirmed.
    Confirm,
    /// A dialog cancelled.
    Cancel,
    /// A dialog's third choice.
    Discard,
}

/// The size of the test window.
const WINDOW: Size = Size::new(1000.0, 700.0);

/// A gui, the clock it is driven with and the pointer it moves.
struct Rig {
    /// The driver.
    gui: Gui<Msg>,
    /// The time of the next event.
    time: Duration,
}

impl Rig {
    /// A rig over a new gui.
    fn new() -> Self {
        Self {
            gui: Gui::new(Theme::default()),
            time: Duration::from_millis(1),
        }
    }

    /// Paints a frame of a tree.
    fn frame<E: Element<Msg>>(&mut self, mut build: impl FnMut(&Theme) -> E) {
        self.gui.set_time(self.time);
        self.gui.frame(WINDOW, 1.0, &mut build);
    }

    /// Advances the clock a little.
    fn tick(&mut self) {
        self.time += Duration::from_millis(16);
        self.gui.set_time(self.time);
    }

    /// Sends an event.
    fn send(&mut self, event: Event) -> Vec<Msg> {
        self.tick();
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

    /// Presses a key.
    fn key(&mut self, key: PhysicalKey) -> Vec<Msg> {
        self.send(Event {
            key,
            pressed: true,
            ..Event::of(EventKind::Key)
        })
    }

    /// Types text.
    fn typed(&mut self, content: &str) -> Vec<Msg> {
        self.send(Event {
            text: content.to_owned(),
            ..Event::of(EventKind::Text)
        })
    }
}

/// A function building the tree of a frame.
type Builder<'a> = Box<dyn FnMut(&Theme) -> Box<dyn Element<Msg>> + 'a>;

/// A rig that paints a tree again after every event it sends, as the editor's
/// loop does, and collects the messages.
struct Session<'a> {
    /// The rig.
    rig: Rig,
    /// Builds the tree.
    build: Builder<'a>,
    /// Every message so far.
    log: Vec<Msg>,
}

impl<'a> Session<'a> {
    /// A session painting `build`.
    fn new(build: impl FnMut(&Theme) -> Box<dyn Element<Msg>> + 'a) -> Self {
        let mut session = Self {
            rig: Rig::new(),
            build: Box::new(build),
            log: Vec::new(),
        };
        session.repaint();
        session
    }

    /// Paints a frame.
    fn repaint(&mut self) {
        let build = &mut self.build;
        self.rig.gui.set_time(self.rig.time);
        self.rig.gui.frame(WINDOW, 1.0, |theme| build(theme));
    }

    /// Records messages and paints again.
    fn after(&mut self, messages: Vec<Msg>) -> Vec<Msg> {
        self.log.extend(messages.iter().cloned());
        self.repaint();
        messages
    }

    /// Moves the pointer.
    fn move_to(&mut self, x: f32, y: f32) -> Vec<Msg> {
        let messages = self.rig.move_to(x, y);
        self.after(messages)
    }

    /// Presses the primary button.
    fn press(&mut self, x: f32, y: f32) -> Vec<Msg> {
        let messages = self.rig.button(MouseButton::Left, true, x, y);
        self.after(messages)
    }

    /// Releases the primary button.
    fn release(&mut self, x: f32, y: f32) -> Vec<Msg> {
        let messages = self.rig.button(MouseButton::Left, false, x, y);
        self.after(messages)
    }

    /// Moves to a point and clicks it.
    fn click(&mut self, x: f32, y: f32) -> Vec<Msg> {
        let mut messages = self.move_to(x, y);
        messages.extend(self.press(x, y));
        messages.extend(self.release(x, y));
        messages
    }

    /// Presses a key.
    fn key(&mut self, key: PhysicalKey) -> Vec<Msg> {
        let messages = self.rig.key(key);
        self.after(messages)
    }

    /// Presses the secondary button and releases it.
    fn right_click(&mut self, x: f32, y: f32) -> Vec<Msg> {
        let mut messages = self.move_to(x, y);
        let down = self.rig.button(MouseButton::Right, true, x, y);
        messages.extend(self.after(down));
        let up = self.rig.button(MouseButton::Right, false, x, y);
        messages.extend(self.after(up));
        messages
    }

    /// Drags from a point to others in steps, releasing at the last, and
    /// returns the messages of the release.
    fn drag(&mut self, from: (f32, f32), via: &[(f32, f32)]) -> Vec<Msg> {
        self.move_to(from.0, from.1);
        self.press(from.0, from.1);
        let mut last = from;
        for point in via {
            self.move_to(point.0, point.1);
            last = *point;
        }
        self.release(last.0, last.1)
    }
}

/// Builds the dock of a state with every panel showing its name.
fn dock_ui(state: &DockState) -> impl Fn(&Theme) -> Box<dyn Element<Msg>> + '_ {
    move |theme| {
        Box::new(
            v_flex()
                .full()
                .child(dock_view(state, theme, Msg::Dock, |id, _| {
                    DockPanel::new(id.as_str(), text(id.as_str().to_owned()))
                })),
        )
    }
}

/// The centre of the first tab of the group holding a panel, and its right
/// part where the close button is.
fn tab_points(session: &mut Session<'_>, state: &DockState, panel: &str) -> (f32, f32, f32) {
    let layout = state.layout(Rect::new(Point::ZERO, WINDOW), 1.0);
    let id = PanelId::new(panel);
    let group = state.group_of(&id).unwrap_or(NodeId(0));
    let rect = layout
        .groups
        .iter()
        .find(|(candidate, _)| *candidate == group)
        .map(|(_, rect)| *rect)
        .unwrap_or_default();
    let (panels, _) = state.group(group).unwrap_or((&[], 0));
    let items: Vec<TabItem> = panels
        .iter()
        .map(|panel| TabItem::new(panel.as_str()))
        .collect();
    let theme = Theme::default();
    let widths = tab_widths(&items, session.rig.gui.text(), &theme);
    let index = panels
        .iter()
        .position(|candidate| *candidate == id)
        .unwrap_or(0);
    let left = rect.left() + widths[..index].iter().sum::<f32>();
    let width = widths[index];
    (
        left + width * 0.4,
        rect.top() + 12.0,
        left + width - 4.0 - 8.0,
    )
}

/// The dock fills the window with the editor layout and reports the central
/// rectangle it left free.
#[test]
fn dock_lays_out_and_reports_the_central_node() {
    let state = DockState::editor_default();
    let mut session = Session::new(dock_ui(&state));
    session.repaint();
    let expected = state.layout(Rect::new(Point::ZERO, WINDOW), 1.0);
    let reported = state.central_rect();
    assert!(
        (reported.left() - expected.central.left()).abs() < 0.01
            && (reported.top() - expected.central.top()).abs() < 0.01
            && (reported.width() - expected.central.width()).abs() < 0.01
            && (reported.height() - expected.central.height()).abs() < 0.01,
        "{reported:?} {:?}",
        expected.central
    );
    assert!(reported.width() > 400.0 && reported.height() > 300.0);
    let middle = reported.center();
    assert_eq!(
        session.rig.gui.hit_test(middle),
        None,
        "the central node is pass-through"
    );
}

/// Clicking a tab activates its panel; clicking its close button closes it.
#[test]
fn tabs_activate_and_close() {
    let mut state = DockState::editor_default();
    let mut session = Session::new(dock_ui(&state));
    let (x, y, close_x) = tab_points(&mut session, &state, "Animation");
    session.rig.move_to(x, y);
    let messages = session.click(x, y);
    assert_eq!(
        messages,
        [Msg::Dock(DockMsg::Activate(PanelId::new("Animation")))]
    );
    drop(session);
    state.apply(&DockMsg::Activate(PanelId::new("Animation")));
    let mut session = Session::new(dock_ui(&state));
    let messages = {
        session.move_to(x, y);
        session.click(close_x, y)
    };
    assert_eq!(
        messages,
        [Msg::Dock(DockMsg::Close(PanelId::new("Animation")))]
    );
}

/// A tab dragged to the middle of another group becomes a tab of it, to an
/// edge splits it, onto the central node docks beside it, and to the window
/// edge docks along the whole window.
#[test]
fn dragging_a_tab_docks_it() {
    let state = DockState::editor_default();
    let layout = state.layout(Rect::new(Point::ZERO, WINDOW), 1.0);
    let group_rect = |name: &str| {
        let group = state.group_of(&PanelId::new(name)).unwrap_or(NodeId(0));
        layout
            .groups
            .iter()
            .find(|(candidate, _)| *candidate == group)
            .map(|(_, rect)| *rect)
            .unwrap_or_default()
    };
    let inspector = group_rect("Inspector");
    let hierarchy_group = state
        .group_of(&PanelId::new("Hierarchy"))
        .unwrap_or(NodeId(0));
    let inspector_group = state
        .group_of(&PanelId::new("Inspector"))
        .unwrap_or(NodeId(0));
    let mut session = Session::new(dock_ui(&state));
    let (x, y, _) = tab_points(&mut session, &state, "Console");

    let middle = inspector.center();
    let messages = session.drag(
        (x, y),
        &[
            (x + 10.0, y - 10.0),
            (middle.x, middle.y),
            (middle.x + 1.0, middle.y),
        ],
    );
    assert_eq!(
        messages,
        [Msg::Dock(DockMsg::Move {
            panel: PanelId::new("Console"),
            target: DockTarget::Tabs {
                group: inspector_group,
                index: 1
            },
        })]
    );

    let near_left = (inspector.left() + 10.0, inspector.center().y);
    let messages = session.drag(
        (x, y),
        &[
            (x + 10.0, y - 10.0),
            near_left,
            (near_left.0 + 1.0, near_left.1),
        ],
    );
    assert_eq!(
        messages,
        [Msg::Dock(DockMsg::Move {
            panel: PanelId::new("Console"),
            target: DockTarget::Beside {
                node: inspector_group,
                edge: Edge::Left
            },
        })]
    );

    let central = layout.central;
    let near_top = (central.center().x, central.top() + 40.0);
    let messages = session.drag(
        (x, y),
        &[
            (x + 10.0, y - 10.0),
            near_top,
            (near_top.0 + 1.0, near_top.1),
        ],
    );
    assert_eq!(
        messages,
        [Msg::Dock(DockMsg::Move {
            panel: PanelId::new("Console"),
            target: DockTarget::Beside {
                node: state.central_id(),
                edge: Edge::Top
            },
        })]
    );

    let window_edge = (WINDOW.width - 6.0, 300.0);
    let messages = session.drag(
        (x, y),
        &[
            (x + 10.0, y - 10.0),
            window_edge,
            (window_edge.0 + 1.0, window_edge.1),
        ],
    );
    assert_eq!(
        messages,
        [Msg::Dock(DockMsg::Move {
            panel: PanelId::new("Console"),
            target: DockTarget::Window(Edge::Right),
        })]
    );

    let (hx, hy, _) = tab_points(&mut session, &state, "Hierarchy");
    let hierarchy = group_rect("Hierarchy");
    let tab_bar_point = (
        hierarchy.left() + hierarchy.width() * 0.9,
        hierarchy.top() + 12.0,
    );
    let messages = session.drag(
        (x, y),
        &[
            (x + 10.0, y - 10.0),
            tab_bar_point,
            (tab_bar_point.0 + 1.0, tab_bar_point.1),
        ],
    );
    assert_eq!(
        messages,
        [Msg::Dock(DockMsg::Move {
            panel: PanelId::new("Console"),
            target: DockTarget::Tabs {
                group: hierarchy_group,
                index: 1
            },
        })]
    );
    let _ = (hx, hy);
}

/// The only tab of a group dropped on its own group does nothing.
#[test]
fn a_lone_tab_has_no_drop_on_itself() {
    let state = DockState::editor_default();
    let layout = state.layout(Rect::new(Point::ZERO, WINDOW), 1.0);
    let group = state
        .group_of(&PanelId::new("Inspector"))
        .unwrap_or(NodeId(0));
    let rect = layout
        .groups
        .iter()
        .find(|(candidate, _)| *candidate == group)
        .map(|(_, rect)| *rect)
        .unwrap_or_default();
    let mut session = Session::new(dock_ui(&state));
    let (x, y, _) = tab_points(&mut session, &state, "Inspector");
    let center = rect.center();
    let messages = session.drag(
        (x, y),
        &[
            (x + 10.0, y + 10.0),
            (center.x, center.y),
            (center.x + 1.0, center.y),
        ],
    );
    assert!(messages.is_empty(), "{messages:?}");
}

/// Dragging a sash resizes the split and reports the end of the drag.
#[test]
fn sashes_resize_and_report() {
    let state = DockState::editor_default();
    let mut session = Session::new(dock_ui(&state));
    let before = state.layout(Rect::new(Point::ZERO, WINDOW), 1.0);
    let (_, sash) = before.sashes[0];
    let at = (sash.center().x, sash.center().y);
    let messages = session.drag(at, &[(at.0, at.1 - 20.0), (at.0, at.1 - 60.0)]);
    assert_eq!(messages, [Msg::Dock(DockMsg::Resized)]);
    let after = state.layout(Rect::new(Point::ZERO, WINDOW), 1.0);
    let moved = before.sashes[0].1.top() - after.sashes[0].1.top();
    assert!((moved - 60.0).abs() < 1.0, "moved {moved}");
    assert!(after.central.height() < before.central.height());
}

/// A tab bar sends selections and closes, and reorders tabs of its own bar.
#[test]
fn document_tabs_select_close_and_reorder() {
    let tabs = tabs_state();
    let build = |_: &Theme| -> Box<dyn Element<Msg>> {
        let items = vec![
            TabItem::new("main.scene").dirty(true),
            TabItem::new("level.scene"),
            TabItem::new("hero.prefab"),
        ];
        Box::new(
            v_flex().full().child(
                tab_bar(1, items, 0, tabs.clone())
                    .on_select(Msg::Select)
                    .on_close(Msg::Close)
                    .on_reorder(Msg::Reorder),
            ),
        )
    };
    let mut session = Session::new(build);
    let theme = Theme::default();
    let items = [
        TabItem::new("main.scene").dirty(true),
        TabItem::new("level.scene"),
        TabItem::new("hero.prefab"),
    ];
    let widths = tab_widths(&items, session.rig.gui.text(), &theme);
    let second = widths[0] + widths[1] * 0.4;
    assert_eq!(session.click(second, 12.0), [Msg::Select(1)]);
    let close = widths[0] + widths[1] - 4.0 - 8.0;
    session.move_to(second, 12.0);
    assert_eq!(session.click(close, 12.0), [Msg::Close(1)]);
    let third = widths[0] + widths[1] + widths[2] * 0.4;
    let beyond = widths[0] + widths[1] + widths[2] + 40.0;
    let messages = session.drag(
        (second, 12.0),
        &[(second + 8.0, 12.0), (beyond, 12.0), (beyond + 1.0, 12.0)],
    );
    assert_eq!(messages, [Msg::Reorder(1, 2)]);
    let front = 3.0;
    let messages = session.drag(
        (third, 12.0),
        &[(third - 8.0, 12.0), (front, 12.0), (front + 1.0, 12.0)],
    );
    assert_eq!(messages, [Msg::Reorder(2, 0)]);
    let same = session.drag(
        (second, 12.0),
        &[(second + 8.0, 12.0), (second + 9.0, 12.0)],
    );
    assert!(same.is_empty(), "{same:?}");
}

/// The active tab shows its dirty marker instead of the close button until hovered.
#[test]
fn active_dirty_tab_shows_marker_not_close() {
    let tabs = tabs_state();
    let build = |_: &Theme| -> Box<dyn Element<Msg>> {
        let items = vec![
            TabItem::new("main.scene").dirty(true),
            TabItem::new("level.scene"),
        ];
        Box::new(v_flex().full().child(tab_bar(3, items, 0, tabs.clone())))
    };
    let mut session = Session::new(build);
    session.rig.gui.record_text(true);
    session.repaint();
    let closes = |session: &Session<'_>| {
        session
            .rig
            .gui
            .text_runs()
            .iter()
            .filter(|(text, _)| text == &crate::icons::CLOSE.to_string())
            .count()
    };
    assert_eq!(closes(&session), 0);
    session.move_to(30.0, 12.0);
    session.repaint();
    assert_eq!(closes(&session), 1);
}

/// Tabs that do not fit scroll with the wheel and reveal the active one.
#[test]
fn overflowing_tabs_scroll() {
    let tabs = tabs_state();
    let build = |_: &Theme| -> Box<dyn Element<Msg>> {
        let items: Vec<TabItem> = (0..30)
            .map(|n| TabItem::new(format!("document {n}")))
            .collect();
        Box::new(
            v_flex()
                .full()
                .child(tab_bar(2, items, 25, tabs.clone()).on_select(Msg::Select)),
        )
    };
    let mut session = Session::new(build);
    let state = tabs.get();
    assert!(state.content > WINDOW.width);
    assert!(state.scroll > 0.0, "the active tab is revealed");
    session.rig.move_to(300.0, 12.0);
    let before = tabs.get().scroll;
    session.rig.send(Event {
        dy: 3.0,
        ..Event::of(EventKind::MouseWheel)
    });
    session.repaint();
    assert!(tabs.get().scroll < before);
}

/// The menus of a bar for the menu tests.
fn menus() -> Vec<Menu<Msg>> {
    vec![
        menu(
            "File",
            vec![
                menu_item("New", Msg::Action("new")).shortcut("Ctrl+N"),
                menu_item("Open", Msg::Action("open")).disabled(),
                menu_separator(),
                submenu(
                    "Recent",
                    vec![
                        menu_item("a.scene", Msg::Action("a")),
                        menu_item("b.scene", Msg::Action("b")),
                    ],
                ),
                menu_item("Quit", Msg::Action("quit")).checked(true),
            ],
        ),
        menu(
            "Edit",
            vec![
                menu_item("Undo", Msg::Action("undo")),
                menu_item("Redo", Msg::Action("redo")),
            ],
        ),
    ]
}

/// The menu bar of the tests inside a column.
fn bar_ui<'a>(state: &'a MenuHandle) -> impl FnMut(&Theme) -> Box<dyn Element<Msg>> + 'a {
    move |_| {
        Box::new(
            v_flex()
                .full()
                .child(menu_bar(menus(), state.clone(), Msg::Closed))
                .child(div().h_full()),
        )
    }
}

/// The centre of a label on the menu bar.
fn label_point(session: &mut Session<'_>, index: usize) -> (f32, f32) {
    let theme = Theme::default();
    let font = theme.body();
    let mut left = 2.0;
    let labels = ["File", "Edit"];
    for label in &labels[..index] {
        left += session.rig.gui.text().measure(label, font).width + 18.0;
    }
    let width = session.rig.gui.text().measure(labels[index], font).width + 18.0;
    (left + width * 0.5, 11.0)
}

/// Where row `row` of a menu opened under a label has its centre.
fn row_point(label_x: f32, rows: &[f32], row: usize) -> (f32, f32) {
    let top = 21.0 + 4.0 + rows[..row].iter().sum::<f32>() + rows[row] * 0.5;
    (label_x, top)
}

/// The heights of the rows of the File menu.
const FILE_ROWS: [f32; 5] = [24.0, 24.0, 9.0, 24.0, 24.0];

/// Clicking a label opens its menu, hovering another label switches, and a
/// click on an item sends its message and closes the menu.
#[test]
fn menu_bar_opens_switches_and_chooses() {
    let state = menu_state();
    let mut session = Session::new(bar_ui(&state));
    let file = label_point(&mut session, 0);
    let edit = label_point(&mut session, 1);
    session.click(file.0, file.1);
    assert_eq!(state.borrow().open, Some(0));
    session.move_to(edit.0, edit.1);
    assert_eq!(state.borrow().open, Some(1));
    session.move_to(file.0, file.1);
    assert_eq!(state.borrow().open, Some(0));
    let new = row_point(file.0, &FILE_ROWS, 0);
    session.move_to(new.0, new.1);
    assert_eq!(state.borrow().path, [0]);
    let messages = session.click(new.0, new.1);
    assert_eq!(messages, [Msg::Action("new")]);
    assert!(!state.borrow().is_open());
}

/// A disabled item cannot be chosen; a click on the open label closes the
/// menu; a press outside dismisses it with the closed message.
#[test]
fn menu_bar_disabled_toggle_and_dismiss() {
    let state = menu_state();
    let mut session = Session::new(bar_ui(&state));
    let file = label_point(&mut session, 0);
    session.click(file.0, file.1);
    let open = row_point(file.0, &FILE_ROWS, 1);
    assert!(session.click(open.0, open.1).is_empty());
    assert!(state.borrow().is_open());
    session.click(file.0, file.1);
    assert!(!state.borrow().is_open());
    session.click(file.0, file.1);
    let messages = session.click(700.0, 400.0);
    assert_eq!(messages, [Msg::Closed]);
    assert!(!state.borrow().is_open());
}

/// The keyboard drives an open menu: arrows move, Right opens a submenu,
/// Escape closes one level and then the menu, Enter chooses.
#[test]
fn menu_keyboard_navigation_through_the_gui() {
    let state = menu_state();
    let mut session = Session::new(bar_ui(&state));
    let file = label_point(&mut session, 0);
    session.click(file.0, file.1);
    assert!(session.key(PhysicalKey::Down).is_empty());
    assert_eq!(state.borrow().path, [0]);
    session.key(PhysicalKey::Down);
    assert_eq!(
        state.borrow().path,
        [3],
        "the disabled item and the separator are skipped"
    );
    session.key(PhysicalKey::Right);
    assert_eq!(state.borrow().path, [3, 0]);
    session.key(PhysicalKey::Down);
    assert_eq!(state.borrow().path, [3, 1]);
    assert!(session.key(PhysicalKey::Escape).is_empty());
    assert_eq!(state.borrow().path, [3]);
    assert!(state.borrow().is_open());
    session.key(PhysicalKey::Right);
    let messages = session.key(PhysicalKey::Enter);
    assert_eq!(messages, [Msg::Action("a")]);
    assert!(!state.borrow().is_open());

    session.click(file.0, file.1);
    session.key(PhysicalKey::Right);
    assert_eq!(state.borrow().open, Some(1));
    let messages = session.key(PhysicalKey::Escape);
    assert_eq!(messages, [Msg::Closed]);
    assert!(!state.borrow().is_open());
}

/// Hovering a submenu row opens its menu beside the row, and the submenu stays
/// inside the window.
#[test]
fn submenus_open_on_hover_inside_the_window() {
    let state = menu_state();
    let mut session = Session::new(bar_ui(&state));
    let file = label_point(&mut session, 0);
    session.click(file.0, file.1);
    let recent = row_point(file.0, &FILE_ROWS, 3);
    session.move_to(recent.0, recent.1);
    assert_eq!(state.borrow().path, [3]);
    assert!(state.borrow().expanded);
    session.repaint();
    let overlays = session.rig.gui.overlay_rects().to_vec();
    assert_eq!(overlays.len(), 2, "{overlays:?}");
    let (sub, root) = (overlays[0], overlays[1]);
    assert!(sub.left() >= root.right() - 1.0, "{root:?} {sub:?}");
    let window = Rect::new(Point::ZERO, WINDOW);
    for rect in &overlays {
        assert!(
            window.contains(rect.origin)
                && rect.right() <= window.right()
                && rect.bottom() <= window.bottom()
        );
    }
    let first = (sub.left() + 20.0, sub.top() + 4.0 + 12.0);
    let messages = session.click(first.0, first.1);
    assert_eq!(messages, [Msg::Action("a")]);
}

/// A context menu opens at the pointer on a secondary click and a click
/// outside closes it; near the corner it is moved to stay inside the window.
#[test]
fn context_menu_opens_at_the_pointer_and_stays_inside() {
    let state = menu_state();
    let build = |_: &Theme| -> Box<dyn Element<Msg>> {
        Box::new(v_flex().full().child(context_menu(
            state.clone(),
            div().full(),
            vec![
                menu_item("Rename", Msg::Action("rename")),
                menu_item("Delete", Msg::Action("delete")),
            ],
            Msg::Closed,
        )))
    };
    let mut session = Session::new(build);
    session.right_click(300.0, 200.0);
    assert_eq!(state.borrow().anchor, Some(Point::new(300.0, 200.0)));
    let rect = session.rig.gui.overlay_rects()[0];
    assert_eq!(rect.origin, Point::new(300.0, 200.0));
    let messages = session.click(310.0, 200.0 + 4.0 + 12.0);
    assert_eq!(messages, [Msg::Action("rename")]);
    assert!(!state.borrow().is_open());

    session.right_click(998.0, 698.0);
    let rect = session.rig.gui.overlay_rects()[0];
    assert!(
        rect.right() <= WINDOW.width - 4.0 + 0.01 && rect.bottom() <= WINDOW.height - 4.0 + 0.01,
        "{rect:?}"
    );
    assert!(rect.left() < 998.0 && rect.top() < 698.0);
    let messages = session.click(100.0, 100.0);
    assert_eq!(messages, [Msg::Closed]);
    assert!(!state.borrow().is_open());
}

/// Popups placed against the window edge keep their whole rectangle inside.
#[test]
fn popup_placement_stays_inside_the_window() {
    let window = Rect::new(Point::ZERO, WINDOW);
    let size = Size::new(200.0, 300.0);
    for point in [
        Point::new(0.0, 0.0),
        Point::new(999.0, 0.0),
        Point::new(0.0, 699.0),
        Point::new(999.0, 699.0),
        Point::new(500.0, 500.0),
    ] {
        let rect = place(Placement::At(point), size, window);
        assert!(rect.left() >= 4.0 && rect.top() >= 4.0, "{rect:?}");
        assert!(rect.right() <= 996.0 && rect.bottom() <= 696.0, "{rect:?}");
    }
    let anchor = Rect::from_xywh(900.0, 650.0, 80.0, 24.0);
    let below = place(Placement::Beside(anchor, Side::Below), size, window);
    assert!(below.bottom() <= anchor.top());
    let right = place(Placement::Beside(anchor, Side::Right), size, window);
    assert!(right.right() <= anchor.left());
}

/// The status bar lays its left items at the left and its right items at the
/// right edge.
#[test]
fn status_bar_spreads_its_items() {
    let left = bounds_cell();
    let right = bounds_cell();
    let mut rig = Rig::new();
    rig.frame(|theme| {
        v_flex().full().child(div().h_full()).child(status_bar(
            theme,
            vec![Box::new(measured(left.clone(), status_text("Ready")))],
            vec![Box::new(measured(right.clone(), status_text("60 fps")))],
        ))
    });
    assert!((left.get().left() - 8.0).abs() < 0.01);
    assert!(
        (right.get().right() - (WINDOW.width - 8.0)).abs() < 0.5,
        "{:?}",
        right.get()
    );
    assert!(left.get().top() > WINDOW.height - 24.0);
}

/// A dialog confirms with Enter or the button once the text is valid, cancels
/// with Escape or its button, and disables confirming while it is invalid.
#[test]
fn dialog_validates_confirms_and_cancels() {
    let name = field_state("", false);
    let build = |theme: &Theme| -> Box<dyn Element<Msg>> {
        Box::new(
            v_flex().full().child(div().h_full()).child(
                dialog("New Scene", Msg::Confirm, Msg::Cancel)
                    .field(FocusId::named("name"), name.clone())
                    .placeholder("Name")
                    .validate(|typed| {
                        typed
                            .contains(' ')
                            .then(|| "names cannot contain spaces".to_owned())
                    })
                    .build(theme),
            ),
        )
    };
    let mut session = Session::new(build);
    session.repaint();
    assert!(
        session.rig.gui.wants_keyboard(),
        "the field is focused when the dialog appears"
    );
    let overlays = session.rig.gui.overlay_rects().to_vec();
    let dialog_rect = overlays[0];
    assert!((dialog_rect.center().x - WINDOW.width * 0.5).abs() < 1.0);
    assert!((dialog_rect.center().y - WINDOW.height * 0.5).abs() < 1.0);

    session.rig.typed("my scene");
    session.repaint();
    let ok = (
        dialog_rect.right() - 12.0 - 55.0,
        dialog_rect.bottom() - 12.0 - 12.0,
    );
    let disabled = session.click(ok.0, ok.1);
    assert!(disabled.is_empty(), "{disabled:?}");
    assert!(
        session.key(PhysicalKey::Enter).is_empty(),
        "Enter does not confirm invalid text"
    );

    name.borrow_mut().edit.set_text("scene");
    session.repaint();
    assert_eq!(session.click(ok.0, ok.1), [Msg::Confirm]);
    let messages = {
        session.rig.gui.focus(FocusId::named("name"));
        session.repaint();
        session.key(PhysicalKey::Enter)
    };
    assert_eq!(messages, [Msg::Confirm]);
    assert_eq!(session.key(PhysicalKey::Escape), [Msg::Cancel]);
    let cancel = (dialog_rect.right() - 12.0 - 110.0 - 8.0 - 55.0, ok.1);
    assert_eq!(session.click(cancel.0, cancel.1), [Msg::Cancel]);
    assert!(
        session.click(5.0, 5.0).is_empty(),
        "a press outside a modal dialog does nothing"
    );
}

/// A dialog without a field confirms with Enter.
#[test]
fn dialog_without_a_field_confirms_with_enter() {
    let build = |theme: &Theme| -> Box<dyn Element<Msg>> {
        Box::new(
            v_flex().full().child(
                dialog("Delete", Msg::Confirm, Msg::Cancel)
                    .line("Delete Assets/old.scene?")
                    .note("This cannot be undone.")
                    .confirm_label("Delete")
                    .build(theme),
            ),
        )
    };
    let mut session = Session::new(build);
    session.repaint();
    assert_eq!(session.key(PhysicalKey::Enter), [Msg::Confirm]);
    assert_eq!(session.key(PhysicalKey::Escape), [Msg::Cancel]);
}

/// A dialog's third button sits between cancel and confirm and sends its own
/// message.
#[test]
fn dialog_alternative_button_sends_its_message() {
    let build = |theme: &Theme| -> Box<dyn Element<Msg>> {
        Box::new(
            v_flex().full().child(
                dialog("Unsaved", Msg::Confirm, Msg::Cancel)
                    .line("Save the changes?")
                    .confirm_label("Save")
                    .alternative("Discard", Msg::Discard)
                    .build(theme),
            ),
        )
    };
    let mut session = Session::new(build);
    session.repaint();
    let rect = session.rig.gui.overlay_rects()[0];
    let y = rect.bottom() - 12.0 - 12.0;
    let confirm = rect.right() - 12.0 - 55.0;
    let discard = confirm - 118.0;
    let cancel = discard - 118.0;
    assert_eq!(session.click(confirm, y), [Msg::Confirm]);
    assert_eq!(session.click(discard, y), [Msg::Discard]);
    assert_eq!(session.click(cancel, y), [Msg::Cancel]);
}

/// Content given to the central node is painted there while the node stays
/// pass-through where the content paints nothing.
#[test]
fn dock_paints_content_in_the_central_node() {
    let state = DockState::editor_default();
    let build = |theme: &Theme| -> Box<dyn Element<Msg>> {
        Box::new(
            v_flex().full().child(dock_view_with(
                &state,
                theme,
                Msg::Dock,
                |id, _| DockPanel::new(id.as_str(), text(id.as_str().to_owned())),
                Some(Box::new(
                    v_flex::<Msg>()
                        .full()
                        .child(div().h(20.0).bg(theme.palette.title_bar)),
                )),
            )),
        )
    };
    let mut session = Session::new(build);
    session.repaint();
    let central = state.central_rect();
    assert!(central.width() > 400.0);
    assert_eq!(session.rig.gui.hit_test(central.center()), None);
}
