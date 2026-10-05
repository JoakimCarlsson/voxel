//! Menus: the menu bar, the menus that drop from it, context menus at the
//! pointer, and the status bar strip that sits under a window.
//!
//! A menu is data: a [`Menu`] holds [`MenuItem`]s, each an action with a
//! message to send, a submenu, or a separator. The open state lives in a
//! [`MenuHandle`] the caller owns, shared with the elements so that hovering,
//! keyboard navigation and clicking can change it without a round trip
//! through the application; what reaches the application is only the message
//! of the action chosen, and the `closed` message sent when the menu is
//! dismissed.
//!
//! An open menu is a popup. A press outside it dismisses it, as popups do;
//! Escape closes the innermost submenu first. While it is open the menu holds
//! keyboard focus: the arrow keys move the highlight, Right and Enter open a
//! submenu or choose an action, Left closes a submenu or moves to the menu on
//! the left, and hovering a row highlights it and opens its submenu.

use std::cell::RefCell;
use std::rc::Rc;

use crate::behavior::Behavior;
use crate::div::{Div, div, h_flex, v_flex};
use crate::draw::RectStyle;
use crate::element::{Element, IntoElement, LayoutContext, PaintContext};
use crate::geometry::{Point, Rect, Size};
use crate::icons;
use crate::input::{CursorShape, FocusId, KeyEvent, PhysicalKey, Response};
use crate::label::{Tone, text};
use crate::popup::{Placement, Popup, Side};
use crate::style::{Length, Style, Styled};
use crate::text::FontStyle;
use crate::theme::Theme;

/// The padding between a menu's edge and its rows.
const PAD: f32 = 4.0;
/// The height of a separator row.
const SEPARATOR_HEIGHT: f32 = 9.0;
/// The width of the column that holds a check mark or an icon.
const MARK_WIDTH: f32 = 18.0;
/// The width of the chevron column of a menu with submenus.
const CHEVRON_WIDTH: f32 = 16.0;
/// The space between a label and a shortcut.
const SHORTCUT_GAP: f32 = 28.0;
/// The least width of a menu.
const MIN_WIDTH: f32 = 168.0;
/// The padding on each side of a menu bar label.
const LABEL_PAD: f32 = 9.0;
/// The name menus take keyboard focus under.
const MENU_FOCUS: FocusId = FocusId::named("voxel_gui.menu");

/// An item that does something when chosen.
#[derive(Clone, Debug)]
pub struct MenuAction<M> {
    /// The words.
    pub label: String,
    /// The shortcut shown at the right, as text.
    pub shortcut: Option<String>,
    /// The check mark: none for an item that is not a toggle.
    pub checked: Option<bool>,
    /// Whether the item can be chosen.
    pub enabled: bool,
    /// The icon in the mark column.
    pub icon: Option<char>,
    /// What choosing the item sends.
    pub message: M,
}

/// An item that opens another menu.
#[derive(Clone, Debug)]
pub struct SubMenu<M> {
    /// The words.
    pub label: String,
    /// The icon in the mark column.
    pub icon: Option<char>,
    /// Whether the submenu can be opened.
    pub enabled: bool,
    /// The items of the submenu.
    pub items: Rc<Vec<MenuItem<M>>>,
}

/// A row of a menu.
#[derive(Clone, Debug)]
pub enum MenuItem<M> {
    /// An item that sends a message.
    Action(MenuAction<M>),
    /// An item that opens a menu.
    Submenu(SubMenu<M>),
    /// A line between groups of items.
    Separator,
}

/// An item that sends `message` when chosen.
pub fn menu_item<M>(label: impl Into<String>, message: M) -> MenuItem<M> {
    MenuItem::Action(MenuAction {
        label: label.into(),
        shortcut: None,
        checked: None,
        enabled: true,
        icon: None,
        message,
    })
}

/// An item that opens a menu of `items`.
pub fn submenu<M>(label: impl Into<String>, items: Vec<MenuItem<M>>) -> MenuItem<M> {
    MenuItem::Submenu(SubMenu {
        label: label.into(),
        icon: None,
        enabled: true,
        items: Rc::new(items),
    })
}

/// A line between groups of items.
pub fn menu_separator<M>() -> MenuItem<M> {
    MenuItem::Separator
}

impl<M> MenuItem<M> {
    /// The item with its shortcut shown at the right.
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        if let Self::Action(action) = &mut self {
            action.shortcut = Some(shortcut.into());
        }
        self
    }

    /// The item as a toggle that is on or off.
    pub fn checked(mut self, checked: bool) -> Self {
        if let Self::Action(action) = &mut self {
            action.checked = Some(checked);
        }
        self
    }

    /// The item with an icon in the mark column.
    pub fn icon(mut self, icon: char) -> Self {
        match &mut self {
            Self::Action(action) => action.icon = Some(icon),
            Self::Submenu(sub) => sub.icon = Some(icon),
            Self::Separator => {}
        }
        self
    }

    /// The item that can be chosen, or not.
    pub fn enabled(mut self, enabled: bool) -> Self {
        match &mut self {
            Self::Action(action) => action.enabled = enabled,
            Self::Submenu(sub) => sub.enabled = enabled,
            Self::Separator => {}
        }
        self
    }

    /// The item that cannot be chosen.
    pub fn disabled(self) -> Self {
        self.enabled(false)
    }

    /// Whether the highlight can rest on the item.
    pub fn selectable(&self) -> bool {
        match self {
            Self::Action(action) => action.enabled,
            Self::Submenu(sub) => sub.enabled,
            Self::Separator => false,
        }
    }

    /// The words, if the item has any.
    pub fn label(&self) -> Option<&str> {
        match self {
            Self::Action(action) => Some(&action.label),
            Self::Submenu(sub) => Some(&sub.label),
            Self::Separator => None,
        }
    }
}

/// A top-level menu of the menu bar.
#[derive(Clone, Debug)]
pub struct Menu<M> {
    /// The words on the bar.
    pub label: String,
    /// The items.
    pub items: Rc<Vec<MenuItem<M>>>,
}

/// A menu for the bar.
pub fn menu<M>(label: impl Into<String>, items: Vec<MenuItem<M>>) -> Menu<M> {
    Menu {
        label: label.into(),
        items: Rc::new(items),
    }
}

/// Which menu is open, and where the highlight is in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuState {
    /// The open top-level menu.
    pub open: Option<usize>,
    /// The highlighted row of each level: all but the last are open submenus.
    pub path: Vec<usize>,
    /// Whether the submenu of the last row is open with no row highlighted yet.
    pub expanded: bool,
    /// Where a context menu opens.
    pub anchor: Option<Point>,
}

/// The state of one menu bar or context menu, shared between the caller and
/// the element.
pub type MenuHandle = Rc<RefCell<MenuState>>;

/// A closed menu.
pub fn menu_state() -> MenuHandle {
    Rc::new(RefCell::new(MenuState::default()))
}

/// What a key did to an open menu.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuNav<M> {
    /// The menu did not use the key.
    Ignored,
    /// The highlight or the open submenus changed.
    Handled,
    /// An action was chosen; the menu has closed.
    Activate(M),
}

/// The items at a depth of the open menu: the list the highlight of that
/// depth is in.
fn list_at<'a, M>(
    menus: &'a [Menu<M>],
    open: usize,
    path: &[usize],
    depth: usize,
) -> Option<&'a [MenuItem<M>]> {
    let mut list: &[MenuItem<M>] = &menus.get(open)?.items;
    for index in path.iter().take(depth) {
        match list.get(*index)? {
            MenuItem::Submenu(sub) => list = &sub.items,
            _ => return None,
        }
    }
    Some(list)
}

/// The selectable row after (or before) `from`, wrapping round; with no
/// starting row, the first (or last).
fn step<M>(items: &[MenuItem<M>], from: Option<usize>, forward: bool) -> Option<usize> {
    let count = items.len();
    (1..=count)
        .map(|offset| match (from, forward) {
            (Some(from), true) => (from + offset) % count,
            (Some(from), false) => (from + count - offset % count) % count,
            (None, true) => offset - 1,
            (None, false) => count - offset,
        })
        .find(|index| items[*index].selectable())
}

impl MenuState {
    /// Closes the menu.
    pub fn close(&mut self) {
        self.open = None;
        self.path.clear();
        self.expanded = false;
        self.anchor = None;
    }

    /// Opens a top-level menu with nothing highlighted.
    pub fn open_menu(&mut self, index: usize) {
        self.open = Some(index);
        self.path.clear();
        self.expanded = false;
    }

    /// Opens a context menu at a point.
    pub fn open_at(&mut self, point: Point) {
        self.open = Some(0);
        self.path.clear();
        self.expanded = false;
        self.anchor = Some(point);
    }

    /// Whether any menu is open.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The pointer came to rest on row `index` of the level `depth`: the
    /// deeper levels close, and a submenu row opens its menu.
    pub fn hover_row(&mut self, depth: usize, index: usize, opens_submenu: bool) {
        self.path.truncate(depth);
        self.path.push(index);
        self.expanded = opens_submenu;
    }

    /// The pointer came to rest on a row of level `depth` that cannot be chosen.
    pub fn hover_blank(&mut self, depth: usize) {
        self.path.truncate(depth);
        self.expanded = false;
    }

    /// Applies a key to the open menus `menus`.
    pub fn navigate<M: Clone>(&mut self, menus: &[Menu<M>], key: PhysicalKey) -> MenuNav<M> {
        let Some(open) = self.open else {
            return MenuNav::Ignored;
        };
        let depth = self.path.len().saturating_sub(1);
        let Some(list) = list_at(menus, open, &self.path, depth) else {
            return MenuNav::Ignored;
        };
        match key {
            PhysicalKey::Down | PhysicalKey::Up => {
                let found = step(list, self.path.last().copied(), key == PhysicalKey::Down);
                self.move_highlight(found)
            }
            PhysicalKey::Home | PhysicalKey::End => {
                let found = step(list, None, key == PhysicalKey::Home);
                self.move_highlight(found)
            }
            PhysicalKey::Right => self.enter_submenu(list).unwrap_or_else(|| {
                if menus.len() > 1 {
                    self.switch_menu(menus, open, true)
                } else {
                    MenuNav::Handled
                }
            }),
            PhysicalKey::Left => {
                if self.path.len() > 1 {
                    self.path.pop();
                    self.expanded = false;
                    MenuNav::Handled
                } else if menus.len() > 1 {
                    self.switch_menu(menus, open, false)
                } else {
                    MenuNav::Handled
                }
            }
            PhysicalKey::Enter | PhysicalKey::KeypadEnter | PhysicalKey::Space => {
                match self.path.last().and_then(|index| list.get(*index)) {
                    Some(MenuItem::Action(action)) if action.enabled => {
                        let message = action.message.clone();
                        self.close();
                        MenuNav::Activate(message)
                    }
                    Some(MenuItem::Submenu(_)) => {
                        self.enter_submenu(list).unwrap_or(MenuNav::Handled)
                    }
                    _ => MenuNav::Handled,
                }
            }
            PhysicalKey::Escape if self.path.len() > 1 => {
                self.path.pop();
                self.expanded = false;
                MenuNav::Handled
            }
            _ => MenuNav::Ignored,
        }
    }

    /// Moves the highlight of the deepest level to a row.
    fn move_highlight<M>(&mut self, found: Option<usize>) -> MenuNav<M> {
        if let Some(index) = found {
            match self.path.last_mut() {
                Some(last) => *last = index,
                None => self.path.push(index),
            }
            self.expanded = false;
        }
        MenuNav::Handled
    }

    /// Opens the submenu of the highlighted row, highlighting its first row.
    fn enter_submenu<M>(&mut self, list: &[MenuItem<M>]) -> Option<MenuNav<M>> {
        let index = *self.path.last()?;
        let MenuItem::Submenu(sub) = list.get(index)? else {
            return None;
        };
        if !sub.enabled {
            return Some(MenuNav::Handled);
        }
        if let Some(first) = step(&sub.items, None, true) {
            self.path.push(first);
        }
        self.expanded = false;
        Some(MenuNav::Handled)
    }

    /// Opens the next or previous top-level menu with its first row
    /// highlighted.
    fn switch_menu<M>(&mut self, menus: &[Menu<M>], from: usize, forward: bool) -> MenuNav<M> {
        let count = menus.len();
        let next = if forward {
            (from + 1) % count
        } else {
            (from + count - 1) % count
        };
        self.open_menu(next);
        if let Some(first) = step(&menus[next].items, None, true) {
            self.path.push(first);
        }
        MenuNav::Handled
    }
}

/// What the parts of one open menu share.
struct MenuContext<M> {
    /// The top-level menus; a context menu has one.
    menus: Rc<Vec<Menu<M>>>,
    /// The open state.
    state: MenuHandle,
}

impl<M: Clone + 'static> MenuContext<M> {
    /// The behaviour every level of the open menu takes: the keyboard.
    fn behavior(&self, autofocus: bool) -> Behavior<M> {
        let menus = self.menus.clone();
        let state = self.state.clone();
        let sink = move |key: &KeyEvent| -> Response<M> {
            if !key.pressed {
                return Response::Ignored;
            }
            match state.borrow_mut().navigate(&menus, key.key) {
                MenuNav::Ignored => Response::Ignored,
                MenuNav::Handled => Response::Consumed,
                MenuNav::Activate(message) => Response::Message(message),
            }
        };
        Behavior {
            focus: Some(MENU_FOCUS),
            autofocus,
            key: Some(Rc::new(sink)),
            ..Behavior::default()
        }
    }
}

/// One level of an open menu: a column of rows.
struct MenuPanel<M> {
    /// What the menu shares.
    context: Rc<MenuContext<M>>,
    /// The rows.
    items: Rc<Vec<MenuItem<M>>>,
    /// How many menus are open outside this one.
    depth: usize,
}

/// The font of the rows.
fn row_font(theme: &crate::theme::Theme) -> FontStyle {
    theme.body()
}

/// The height of an ordinary row.
fn row_height(theme: &crate::theme::Theme) -> f32 {
    row_font(theme).line_height + 6.0
}

impl<M: Clone + 'static> MenuPanel<M> {
    /// The widths of the label and shortcut columns.
    fn columns(&self, cx: &mut LayoutContext<'_>) -> (f32, f32, bool) {
        let font = row_font(cx.theme);
        let mut label: f32 = 0.0;
        let mut shortcut: f32 = 0.0;
        let mut chevron = false;
        for item in self.items.iter() {
            match item {
                MenuItem::Action(action) => {
                    label = label.max(cx.measure_text(&action.label, font).width);
                    if let Some(text) = &action.shortcut {
                        shortcut = shortcut.max(cx.measure_text(text, font).width);
                    }
                }
                MenuItem::Submenu(sub) => {
                    label = label.max(cx.measure_text(&sub.label, font).width);
                    chevron = true;
                }
                MenuItem::Separator => {}
            }
        }
        (label, shortcut, chevron)
    }

    /// Paints the glyph or check in a row's mark column.
    fn paint_mark(
        &self,
        cx: &mut PaintContext<'_, M>,
        row: Rect,
        checked: Option<bool>,
        icon: Option<char>,
        color: crate::color::Rgba,
    ) {
        let glyph = match (checked, icon) {
            (Some(true), _) => Some(icons::CHECK),
            (Some(false), _) => None,
            (None, icon) => icon,
        };
        if let Some(glyph) = glyph {
            let style = cx.theme.icon_font(14.0).with_line_height(14.0);
            let origin = Point::new(row.left() + 6.0, row.top() + (row.height() - 14.0) * 0.5);
            cx.draw_text(origin, &glyph.to_string(), style, color);
        }
    }

    /// The behaviour of an action row.
    fn action_behavior(&self, index: usize, action: &MenuAction<M>) -> Behavior<M> {
        let depth = self.depth;
        let hover_state = self.context.state.clone();
        let enabled = action.enabled;
        let mut behavior = Behavior {
            hover: Some(Rc::new(move |over| {
                if over {
                    let mut state = hover_state.borrow_mut();
                    if enabled {
                        state.hover_row(depth, index, false);
                    } else {
                        state.hover_blank(depth);
                    }
                }
                None
            })),
            cursor: Some(CursorShape::Arrow),
            ..Behavior::default()
        };
        if enabled {
            let state = self.context.state.clone();
            let message = action.message.clone();
            behavior.click = Some(Rc::new(move |_| {
                state.borrow_mut().close();
                Some(message.clone())
            }));
        }
        behavior
    }

    /// The behaviour of a submenu row.
    fn submenu_behavior(&self, index: usize, enabled: bool) -> Behavior<M> {
        let depth = self.depth;
        let hover_state = self.context.state.clone();
        let click_state = self.context.state.clone();
        Behavior {
            hover: Some(Rc::new(move |over| {
                if over {
                    let mut state = hover_state.borrow_mut();
                    if enabled {
                        state.hover_row(depth, index, true);
                    } else {
                        state.hover_blank(depth);
                    }
                }
                None
            })),
            click: enabled.then(|| {
                Rc::new(move |_: crate::input::PointerEvent| {
                    click_state.borrow_mut().hover_row(depth, index, true);
                    None
                }) as crate::behavior::Handler<_, _>
            }),
            cursor: Some(CursorShape::Arrow),
            ..Behavior::default()
        }
    }
}

impl<M: Clone + 'static> Element<M> for MenuPanel<M> {
    /// A menu is as large as its rows.
    fn layout_style(&self) -> Style {
        Style::default()
    }

    /// The widest row by the height of all rows.
    fn measure(&mut self, _available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let (label, shortcut, chevron) = self.columns(cx);
        let mut width = PAD * 2.0 + MARK_WIDTH + 6.0 + label + 12.0;
        if shortcut > 0.0 {
            width += SHORTCUT_GAP + shortcut;
        }
        if chevron {
            width += CHEVRON_WIDTH;
        }
        let rows = row_height(cx.theme);
        let height: f32 = self
            .items
            .iter()
            .map(|item| match item {
                MenuItem::Separator => SEPARATOR_HEIGHT,
                _ => rows,
            })
            .sum();
        Size::new(width.max(MIN_WIDTH), height + PAD * 2.0)
    }

    /// Paints the frame and the rows, registers them, and opens the submenu
    /// the state says is open.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let palette = cx.theme.palette;
        let accent = cx.theme.accent;
        let font = row_font(cx.theme);
        let rows = row_height(cx.theme);
        cx.rect(
            bounds,
            &RectStyle::filled(palette.panel_background)
                .rounded(cx.theme.metrics.radius + 1.0)
                .bordered(cx.theme.metrics.border, palette.border),
        );
        let (_, shortcut_width, has_chevron) = self.columns(&mut cx.layout());
        let state = self.context.state.borrow().clone();
        let highlighted = state.path.get(self.depth).copied();
        let depth = self.depth;
        cx.begin_region(bounds, self.context.behavior(depth == 0));
        let mut y = bounds.top() + PAD;
        let mut open_submenu = None;
        let items = self.items.clone();
        for (index, item) in items.iter().enumerate() {
            if matches!(item, MenuItem::Separator) {
                let line = Rect::from_xywh(
                    bounds.left() + PAD + 2.0,
                    y + (SEPARATOR_HEIGHT * 0.5).floor(),
                    bounds.width() - (PAD + 2.0) * 2.0,
                    1.0,
                );
                cx.fill_rect(line, palette.border);
                y += SEPARATOR_HEIGHT;
                continue;
            }
            let row = Rect::from_xywh(bounds.left() + PAD, y, bounds.width() - PAD * 2.0, rows);
            y += rows;
            let lit = highlighted == Some(index) && item.selectable();
            if lit {
                cx.rect(
                    row,
                    &RectStyle::filled(accent.alpha(0.28)).rounded(cx.theme.metrics.radius),
                );
            }
            let (label, enabled, color) = match item {
                MenuItem::Action(action) => (
                    &action.label,
                    action.enabled,
                    if action.enabled {
                        palette.text
                    } else {
                        palette.text_disabled
                    },
                ),
                MenuItem::Submenu(sub) => (
                    &sub.label,
                    sub.enabled,
                    if sub.enabled {
                        palette.text
                    } else {
                        palette.text_disabled
                    },
                ),
                MenuItem::Separator => continue,
            };
            let _ = enabled;
            let text_top = row.top() + (row.height() - font.line_height) * 0.5;
            let label_left = row.left() + MARK_WIDTH + 6.0;
            match item {
                MenuItem::Action(action) => {
                    cx.begin_region(row, self.action_behavior(index, action));
                    self.paint_mark(
                        cx,
                        row,
                        action.checked,
                        action.icon,
                        if action.enabled { accent } else { color },
                    );
                    cx.draw_text(Point::new(label_left, text_top), label, font, color);
                    if let Some(shortcut) = &action.shortcut {
                        let right =
                            row.right() - 8.0 - if has_chevron { CHEVRON_WIDTH } else { 0.0 };
                        let width = cx.measure_text(shortcut, font).width.min(shortcut_width);
                        cx.draw_text(
                            Point::new(right - width, text_top),
                            shortcut,
                            font,
                            if action.enabled {
                                palette.text_secondary
                            } else {
                                palette.text_disabled
                            },
                        );
                    }
                    cx.end_region();
                }
                MenuItem::Submenu(sub) => {
                    cx.begin_region(row, self.submenu_behavior(index, sub.enabled));
                    self.paint_mark(cx, row, None, sub.icon, color);
                    cx.draw_text(Point::new(label_left, text_top), label, font, color);
                    let style = cx.theme.icon_font(12.0).with_line_height(12.0);
                    cx.draw_text(
                        Point::new(row.right() - 18.0, row.top() + (row.height() - 12.0) * 0.5),
                        &icons::CHEVRON_RIGHT.to_string(),
                        style,
                        color,
                    );
                    cx.end_region();
                    let opened = highlighted == Some(index)
                        && sub.enabled
                        && (state.path.len() > depth + 1
                            || (state.path.len() == depth + 1 && state.expanded));
                    if opened {
                        let anchor =
                            Rect::from_xywh(bounds.left(), row.top() - PAD, bounds.width(), rows);
                        open_submenu = Some((anchor, sub.items.clone()));
                    }
                }
                MenuItem::Separator => {}
            }
        }
        cx.end_region();
        if let Some((anchor, items)) = open_submenu {
            let mut popup = Popup::new(
                Placement::Beside(anchor, Side::Right),
                MenuPanel {
                    context: self.context.clone(),
                    items,
                    depth: depth + 1,
                },
            );
            popup.paint(Rect::ZERO, cx);
        }
    }
}

/// The popup of an open menu, dismissed by a press outside or Escape.
fn menu_popup<M: Clone + 'static>(
    context: &Rc<MenuContext<M>>,
    items: Rc<Vec<MenuItem<M>>>,
    placement: Placement,
    closed: &M,
    ignore: Option<Rect>,
) -> Popup<M> {
    let state = context.state.clone();
    let closed = closed.clone();
    let mut popup = Popup::new(
        placement,
        MenuPanel {
            context: context.clone(),
            items,
            depth: 0,
        },
    )
    .on_dismiss_with(move || {
        state.borrow_mut().close();
        closed.clone()
    });
    if let Some(area) = ignore {
        popup = popup.ignore_press_in(area);
    }
    popup
}

/// The strip of top-level menus along the top of a window.
pub struct MenuBar<M> {
    /// The menus.
    menus: Rc<Vec<Menu<M>>>,
    /// The open state.
    state: MenuHandle,
    /// What dismissing an open menu sends.
    closed: M,
    /// Elements laid out at the right end of the bar.
    trailing: Vec<Box<dyn Element<M>>>,
}

/// A menu bar of `menus`. `closed` is sent after the state has closed when a
/// menu is dismissed without choosing anything.
pub fn menu_bar<M: Clone + 'static>(
    menus: Vec<Menu<M>>,
    state: MenuHandle,
    closed: M,
) -> MenuBar<M> {
    MenuBar {
        menus: Rc::new(menus),
        state,
        closed,
        trailing: Vec::new(),
    }
}

impl<M> MenuBar<M> {
    /// Adds an element at the right end of the bar, such as the Play button.
    pub fn trailing(mut self, element: impl IntoElement<M>) -> Self {
        self.trailing.push(element.into_element());
        self
    }
}

impl<M: Clone + 'static> Element<M> for MenuBar<M> {
    /// The bar is as wide as the room offered.
    fn layout_style(&self) -> Style {
        Style {
            width: Length::Full,
            ..Style::default()
        }
    }

    /// The room offered across and the height of a control.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let width = if available.width.is_finite() {
            available.width
        } else {
            0.0
        };
        Size::new(width, cx.theme.control_height())
    }

    /// Paints the labels, registers them, and opens the popup of the open menu.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let palette = cx.theme.palette;
        let font = row_font(cx.theme);
        cx.fill_rect(bounds, palette.title_bar);
        cx.fill_rect(
            Rect::from_xywh(bounds.left(), bounds.bottom() - 1.0, bounds.width(), 1.0),
            palette.border,
        );
        let background_state = self.state.clone();
        cx.begin_region(
            bounds,
            Behavior {
                click: Some(Rc::new(move |_| {
                    background_state.borrow_mut().close();
                    None
                })),
                ..Behavior::default()
            },
        );
        let open = self
            .state
            .borrow()
            .open
            .filter(|_| self.state.borrow().anchor.is_none());
        let mut x = bounds.left() + 2.0;
        let mut opened = None;
        for (index, menu) in self.menus.iter().enumerate() {
            let width = cx.measure_text(&menu.label, font).width + LABEL_PAD * 2.0;
            let label = Rect::from_xywh(x, bounds.top() + 2.0, width, bounds.height() - 5.0);
            x += width;
            let click_state = self.state.clone();
            let hover_state = self.state.clone();
            let interaction = cx.begin_region(
                label,
                Behavior {
                    click: Some(Rc::new(move |_| {
                        let mut state = click_state.borrow_mut();
                        if state.open == Some(index) {
                            state.close();
                        } else {
                            state.open_menu(index);
                        }
                        None
                    })),
                    hover: Some(Rc::new(move |over| {
                        let mut state = hover_state.borrow_mut();
                        if over && state.open.is_some() && state.open != Some(index) {
                            state.open_menu(index);
                        }
                        None
                    })),
                    cursor: Some(CursorShape::Arrow),
                    ..Behavior::default()
                },
            );
            let is_open = open == Some(index);
            if is_open {
                cx.rect(
                    label,
                    &RectStyle::filled(palette.input_active).rounded(cx.theme.metrics.radius),
                );
            } else if interaction.hovered {
                cx.rect(
                    label,
                    &RectStyle::filled(palette.input_hovered).rounded(cx.theme.metrics.radius),
                );
            }
            let top = label.top() + (label.height() - font.line_height) * 0.5;
            cx.draw_text(
                Point::new(label.left() + LABEL_PAD, top),
                &menu.label,
                font,
                palette.text,
            );
            cx.end_region();
            if is_open {
                opened = Some((label, menu.items.clone()));
            }
        }
        cx.end_region();
        if !self.trailing.is_empty() {
            let mut right = bounds.right() - 4.0;
            for element in self.trailing.iter_mut().rev() {
                let size =
                    element.measure(Size::new(bounds.width(), bounds.height()), &mut cx.layout());
                let top = bounds.top() + (bounds.height() - size.height) * 0.5;
                right -= size.width;
                element.paint(Rect::new(Point::new(right, top), size), cx);
                right -= 4.0;
            }
        }
        if let Some((label, items)) = opened {
            let context = Rc::new(MenuContext {
                menus: self.menus.clone(),
                state: self.state.clone(),
            });
            let mut popup = menu_popup(
                &context,
                items,
                Placement::Beside(label, Side::Below),
                &self.closed,
                Some(bounds),
            );
            popup.paint(Rect::ZERO, cx);
        }
    }
}

/// An element with a context menu opening at the pointer on a secondary click.
pub struct ContextMenu<M> {
    /// What the menu opens over.
    child: Box<dyn Element<M>>,
    /// The items.
    menus: Rc<Vec<Menu<M>>>,
    /// The open state.
    state: MenuHandle,
    /// What dismissing the menu sends.
    closed: M,
    /// What opening the menu sends, given the pointer.
    on_open: Option<Rc<dyn Fn(Point) -> M>>,
}

/// `child`, with a context menu of `items` opening where it is clicked with the
/// secondary button. The state is closed again by a press outside, Escape or a
/// chosen item; `closed` is sent for a dismissal.
pub fn context_menu<M: Clone + 'static>(
    state: MenuHandle,
    child: impl IntoElement<M>,
    items: Vec<MenuItem<M>>,
    closed: M,
) -> ContextMenu<M> {
    ContextMenu {
        child: child.into_element(),
        menus: Rc::new(vec![menu("", items)]),
        state,
        closed,
        on_open: None,
    }
}

impl<M> ContextMenu<M> {
    /// Sends what `build` makes of the pointer when the menu opens, for the
    /// host to note what was clicked.
    pub fn on_open(mut self, build: impl Fn(Point) -> M + 'static) -> Self {
        self.on_open = Some(Rc::new(build));
        self
    }
}

impl<M: Clone + 'static> Element<M> for ContextMenu<M> {
    /// Laid out as the child is.
    fn layout_style(&self) -> Style {
        self.child.layout_style()
    }

    /// Whatever the child measures to.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        self.child.measure(available, cx)
    }

    /// Paints the child over a region that opens the menu, then the menu.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let state = self.state.clone();
        let on_open = self.on_open.clone();
        cx.begin_region(
            bounds,
            Behavior {
                secondary_click: Some(Rc::new(move |event| {
                    state.borrow_mut().open_at(event.position);
                    on_open.as_ref().map(|build| build(event.position))
                })),
                ..Behavior::default()
            },
        );
        self.child.paint(bounds, cx);
        cx.end_region();
        let (open, anchor) = {
            let state = self.state.borrow();
            (state.open, state.anchor)
        };
        if let (Some(_), Some(anchor)) = (open, anchor) {
            let context = Rc::new(MenuContext {
                menus: self.menus.clone(),
                state: self.state.clone(),
            });
            let items = self.menus[0].items.clone();
            let mut popup = menu_popup(&context, items, Placement::At(anchor), &self.closed, None);
            popup.paint(Rect::ZERO, cx);
        }
    }
}

/// A status bar: a strip with elements gathered at the left and at the right.
pub fn status_bar<M: 'static>(
    theme: &Theme,
    left: Vec<Box<dyn Element<M>>>,
    right: Vec<Box<dyn Element<M>>>,
) -> Div<M> {
    v_flex()
        .w_full()
        .bg(theme.palette.title_bar)
        .child(div().w_full().h(1.0).bg(theme.palette.border))
        .child(
            h_flex()
                .w_full()
                .h(22.0)
                .px(8.0)
                .items_center()
                .justify_between()
                .child(h_flex().gap(10.0).items_center().children(left))
                .child(h_flex().gap(10.0).items_center().children(right)),
        )
}

/// A piece of small secondary text for a status bar.
pub fn status_text(content: impl Into<std::borrow::Cow<'static, str>>) -> crate::label::Text {
    text(content).small().tone(Tone::Secondary)
}

/// A thin vertical divider between status bar items.
pub fn status_divider<M: 'static>(theme: &Theme) -> Div<M> {
    div().w(1.0).h(12.0).bg(theme.palette.border)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tree for navigation: File (New, Open, ---, Recent > (A, B), Quit)
    /// and Edit (Undo, Redo (disabled), Copy).
    fn menus() -> Vec<Menu<&'static str>> {
        vec![
            menu(
                "File",
                vec![
                    menu_item("New", "new"),
                    menu_item("Open", "open").disabled(),
                    menu_separator(),
                    submenu("Recent", vec![menu_item("A", "a"), menu_item("B", "b")]),
                    menu_item("Quit", "quit"),
                ],
            ),
            menu(
                "Edit",
                vec![
                    menu_item("Undo", "undo"),
                    menu_item("Redo", "redo").disabled(),
                    menu_item("Copy", "copy"),
                ],
            ),
        ]
    }

    /// An open state.
    fn opened(index: usize) -> MenuState {
        let mut state = MenuState::default();
        state.open_menu(index);
        state
    }

    /// Arrow keys skip disabled rows and separators and wrap round.
    #[test]
    fn vertical_navigation_skips_and_wraps() {
        let menus = menus();
        let mut state = opened(0);
        assert_eq!(state.navigate(&menus, PhysicalKey::Down), MenuNav::Handled);
        assert_eq!(state.path, [0]);
        state.navigate(&menus, PhysicalKey::Down);
        assert_eq!(
            state.path,
            [3],
            "Open is disabled and the separator is skipped"
        );
        state.navigate(&menus, PhysicalKey::Down);
        assert_eq!(state.path, [4]);
        state.navigate(&menus, PhysicalKey::Down);
        assert_eq!(state.path, [0]);
        state.navigate(&menus, PhysicalKey::Up);
        assert_eq!(state.path, [4]);
        state.navigate(&menus, PhysicalKey::Home);
        assert_eq!(state.path, [0]);
        state.navigate(&menus, PhysicalKey::End);
        assert_eq!(state.path, [4]);
    }

    /// Up with nothing highlighted starts at the last row.
    #[test]
    fn up_starts_at_the_end() {
        let menus = menus();
        let mut state = opened(1);
        state.navigate(&menus, PhysicalKey::Up);
        assert_eq!(state.path, [2]);
    }

    /// Right opens a submenu, Left and Escape close it one level at a time.
    #[test]
    fn submenus_open_and_close() {
        let menus = menus();
        let mut state = opened(0);
        state.navigate(&menus, PhysicalKey::Down);
        state.navigate(&menus, PhysicalKey::Down);
        assert_eq!(state.path, [3]);
        state.navigate(&menus, PhysicalKey::Right);
        assert_eq!(state.path, [3, 0]);
        state.navigate(&menus, PhysicalKey::Down);
        assert_eq!(state.path, [3, 1]);
        assert_eq!(
            state.navigate(&menus, PhysicalKey::Escape),
            MenuNav::Handled
        );
        assert_eq!(state.path, [3]);
        state.navigate(&menus, PhysicalKey::Right);
        assert_eq!(state.navigate(&menus, PhysicalKey::Left), MenuNav::Handled);
        assert_eq!(state.path, [3]);
        assert_eq!(
            state.navigate(&menus, PhysicalKey::Escape),
            MenuNav::Ignored
        );
        assert!(state.is_open());
    }

    /// Left and Right at the top level move between the menus of the bar.
    #[test]
    fn horizontal_navigation_switches_menus() {
        let menus = menus();
        let mut state = opened(0);
        state.navigate(&menus, PhysicalKey::Down);
        state.navigate(&menus, PhysicalKey::Right);
        assert_eq!(state.open, Some(1));
        assert_eq!(state.path, [0]);
        state.navigate(&menus, PhysicalKey::Left);
        assert_eq!(state.open, Some(0));
        state.navigate(&menus, PhysicalKey::Left);
        assert_eq!(state.open, Some(1));
    }

    /// Enter chooses an action and closes the menu; on a submenu it opens it;
    /// on a disabled row nothing happens.
    #[test]
    fn enter_chooses() {
        let menus = menus();
        let mut state = opened(0);
        state.navigate(&menus, PhysicalKey::Down);
        assert_eq!(
            state.navigate(&menus, PhysicalKey::Enter),
            MenuNav::Activate("new")
        );
        assert!(!state.is_open());

        let mut state = opened(0);
        state.navigate(&menus, PhysicalKey::End);
        state.navigate(&menus, PhysicalKey::Up);
        assert_eq!(state.navigate(&menus, PhysicalKey::Enter), MenuNav::Handled);
        assert_eq!(state.path, [3, 0]);
        assert_eq!(
            state.navigate(&menus, PhysicalKey::Space),
            MenuNav::Activate("a")
        );
        assert!(!state.is_open());

        let mut state = opened(0);
        state.hover_row(0, 1, false);
        assert_eq!(state.navigate(&menus, PhysicalKey::Enter), MenuNav::Handled);
        assert!(state.is_open());
    }

    /// Keys mean nothing to a closed menu or to unrelated keys.
    #[test]
    fn other_keys_pass_by() {
        let menus = menus();
        let mut closed = MenuState::default();
        assert_eq!(closed.navigate(&menus, PhysicalKey::Down), MenuNav::Ignored);
        let mut state = opened(0);
        assert_eq!(state.navigate(&menus, PhysicalKey::A), MenuNav::Ignored);
    }

    /// Hovering truncates the open levels and a submenu row opens its menu.
    #[test]
    fn hover_moves_the_highlight() {
        let mut state = opened(0);
        state.hover_row(0, 3, true);
        assert_eq!(state.path, [3]);
        assert!(state.expanded);
        state.hover_row(1, 1, false);
        assert_eq!(state.path, [3, 1]);
        state.hover_row(0, 0, false);
        assert_eq!(state.path, [0]);
        assert!(!state.expanded);
        state.hover_blank(0);
        assert!(state.path.is_empty());
    }

    /// Item builders set what they say.
    #[test]
    fn builders() {
        let item = menu_item("Save", 1)
            .shortcut("Ctrl+S")
            .checked(true)
            .icon(icons::SAVE)
            .disabled();
        match item {
            MenuItem::Action(action) => {
                assert_eq!(action.shortcut.as_deref(), Some("Ctrl+S"));
                assert_eq!(action.checked, Some(true));
                assert_eq!(action.icon, Some(icons::SAVE));
                assert!(!action.enabled);
            }
            _ => panic!("not an action"),
        }
        assert!(!menu_separator::<u8>().selectable());
        assert!(submenu("x", vec![menu_item("y", 1)]).selectable());
        assert_eq!(submenu::<u8>("x", Vec::new()).label(), Some("x"));
    }
}
