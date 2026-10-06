//! The combo box: a choice from a list in a popup.
//!
//! The closed box shows the chosen item and a chevron. A click opens a popup
//! below it (above when there is no room) holding the items; clicking one
//! chooses it, the arrow keys, Home, End and Enter do the same from the
//! keyboard, and Escape or a press outside closes the popup without a choice.
//! With [`Combo::searchable`] the popup starts with a text field that keeps
//! only the items containing what is typed.

use std::rc::Rc;

use crate::behavior::{Behavior, Interactive};
use crate::draw::RectStyle;
use crate::element::{Element, LayoutContext, PaintContext};
use crate::field::{FieldHandle, field, field_state};
use crate::geometry::{Rect, Size};
use crate::icons;
use crate::input::{CursorShape, FocusId, KeyEvent, PhysicalKey, Response};
use crate::paint_kit::{centered_y, draw_glyph, draw_text_at, paint_frame};
use crate::patch::{Dismiss, paint_dropdown, patched};
use crate::popup::Side;
use crate::scroll::{ScrollHandle, scroll_area, scroll_state};
use crate::states::Shared;
use crate::style::{Length, Style, Styled};

/// How many rows the popup shows before it scrolls.
const MAX_ROWS: usize = 10;
/// The space between the popup's edge and its content.
const POPUP_PADDING: f32 = 3.0;

/// One choice of a combo box.
#[derive(Clone, Debug, PartialEq)]
pub struct ComboItem {
    /// The words.
    pub label: String,
    /// An icon shown before the words.
    pub icon: Option<char>,
    /// Whether the item cannot be chosen.
    pub disabled: bool,
}

impl ComboItem {
    /// An item with a label.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            disabled: false,
        }
    }

    /// The item with an icon.
    pub fn with_icon(mut self, icon: char) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The item, unable to be chosen.
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }
}

impl From<&str> for ComboItem {
    /// An item with the text as its label.
    fn from(label: &str) -> Self {
        Self::new(label)
    }
}

impl From<String> for ComboItem {
    /// An item with the text as its label.
    fn from(label: String) -> Self {
        Self::new(label)
    }
}

/// What a combo box keeps between frames.
pub struct ComboState {
    /// Whether the popup is open.
    open: bool,
    /// The position in the visible items that the keyboard or pointer is on.
    highlighted: usize,
    /// The text of the search field.
    filter: FieldHandle,
    /// The filter the highlight was last reset for.
    seen_filter: String,
    /// How far the list is scrolled.
    scroll: ScrollHandle,
}

impl Default for ComboState {
    /// A closed combo box.
    fn default() -> Self {
        Self {
            open: false,
            highlighted: 0,
            filter: field_state("", false),
            seen_filter: String::new(),
            scroll: scroll_state(),
        }
    }
}

impl ComboState {
    /// Whether the popup is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the popup with nothing typed in the search field.
    pub fn open(&mut self, highlight: usize) {
        self.open = true;
        self.highlighted = highlight;
        self.seen_filter.clear();
        let mut filter = self.filter.borrow_mut();
        filter.edit.set_text("");
        filter.modified = false;
    }

    /// Closes the popup.
    pub fn close(&mut self) {
        self.open = false;
    }

    /// The position in the visible items that is highlighted.
    pub fn highlighted(&self) -> usize {
        self.highlighted
    }

    /// The text typed into the search field.
    pub fn filter_text(&self) -> String {
        self.filter.borrow().edit.text().to_owned()
    }
}

/// The state of one combo box, shared with the caller.
pub type ComboHandle = Shared<ComboState>;

/// A fresh, closed combo state.
pub fn combo_state() -> ComboHandle {
    ComboHandle::default()
}

/// The positions in `items` whose labels contain `filter`, ignoring case.
pub fn filter_items(items: &[ComboItem], filter: &str) -> Vec<usize> {
    let needle = filter.trim().to_lowercase();
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| needle.is_empty() || item.label.to_lowercase().contains(&needle))
        .map(|(index, _)| index)
        .collect()
}

/// A callback given the chosen item.
type Choose<M> = Rc<dyn Fn(usize) -> M>;

/// A choice from a list.
pub struct Combo<M> {
    /// The name of the box and, indexed, of the parts of its popup.
    id: FocusId,
    /// The state kept between frames.
    state: ComboHandle,
    /// The choices.
    items: Rc<Vec<ComboItem>>,
    /// The chosen item.
    selected: Option<usize>,
    /// Shown while nothing is chosen.
    placeholder: String,
    /// What choosing an item sends, given its position in the list.
    on_select: Option<Choose<M>>,
    /// Whether the popup has a search field.
    searchable: bool,
    /// Whether the box refuses input.
    disabled: bool,
    /// How the box is sized in its parent.
    style: Style,
    /// The behaviour the caller added.
    behavior: Behavior<M>,
}

/// A combo box over `items` with `selected` chosen.
pub fn combo<M, I>(
    id: FocusId,
    state: ComboHandle,
    items: impl IntoIterator<Item = I>,
    selected: Option<usize>,
) -> Combo<M>
where
    I: Into<ComboItem>,
{
    Combo {
        id,
        state,
        items: Rc::new(items.into_iter().map(Into::into).collect()),
        selected,
        placeholder: String::new(),
        on_select: None,
        searchable: false,
        disabled: false,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
        behavior: Behavior::default(),
    }
}

impl<M> Combo<M> {
    /// Sends what `build` makes of the position of the item chosen.
    pub fn on_select(mut self, build: impl Fn(usize) -> M + 'static) -> Self {
        self.on_select = Some(Rc::new(build));
        self
    }

    /// Shows `text` while no item is chosen.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Adds a search field to the popup.
    pub fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }

    /// Refuses input and draws the box dim.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl<M> Styled for Combo<M> {
    /// How the box is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Interactive<M> for Combo<M> {
    /// The behaviour the caller adds to the closed box.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

/// The position of the item after or before `from` that can be chosen.
fn step_enabled(items: &[ComboItem], visible: &[usize], from: usize, forward: bool) -> usize {
    let mut at = from;
    loop {
        let next = if forward {
            at + 1
        } else {
            match at.checked_sub(1) {
                Some(previous) => previous,
                None => return from,
            }
        };
        if next >= visible.len() {
            return from;
        }
        at = next;
        if !items[visible[at]].disabled {
            return at;
        }
    }
}

/// Where the keyboard puts the highlight, given a key; none when the key does
/// not move it.
fn moved_highlight(
    items: &[ComboItem],
    visible: &[usize],
    from: usize,
    key: PhysicalKey,
) -> Option<usize> {
    let last = visible.len().checked_sub(1)?;
    let first_enabled = || (0..=last).find(|at| !items[visible[*at]].disabled);
    let last_enabled = || (0..=last).rev().find(|at| !items[visible[*at]].disabled);
    match key {
        PhysicalKey::Down => Some(step_enabled(items, visible, from, true)),
        PhysicalKey::Up => Some(step_enabled(items, visible, from, false)),
        PhysicalKey::Home => first_enabled(),
        PhysicalKey::End => last_enabled(),
        PhysicalKey::PageDown => Some((from + MAX_ROWS).min(last)),
        PhysicalKey::PageUp => Some(from.saturating_sub(MAX_ROWS)),
        _ => None,
    }
}

/// What the keyboard does in an open popup.
struct PopupKeys<M> {
    /// The state.
    state: ComboHandle,
    /// The choices.
    items: Rc<Vec<ComboItem>>,
    /// The items shown, as positions in the choices.
    visible: Rc<Vec<usize>>,
    /// What choosing sends.
    on_select: Option<Choose<M>>,
    /// The height of a row, for scrolling the highlight into view.
    row_height: f32,
    /// Whether Space chooses (it types in a search field).
    space_chooses: bool,
}

impl<M> PopupKeys<M> {
    /// Applies a key to the open popup.
    fn handle(&self, key: &KeyEvent) -> Response<M> {
        if !key.pressed {
            return Response::Ignored;
        }
        let mut state = self.state.borrow_mut();
        if let Some(to) = moved_highlight(&self.items, &self.visible, state.highlighted, key.key) {
            state.highlighted = to;
            let row = Rect::from_xywh(0.0, to as f32 * self.row_height, 1.0, self.row_height);
            let handle = state.scroll.clone();
            drop(state);
            let mut scroll = handle.get();
            scroll.reveal(row, 0.0);
            handle.set(scroll);
            return Response::Consumed;
        }
        let chooses = match key.key {
            PhysicalKey::Enter | PhysicalKey::KeypadEnter => true,
            PhysicalKey::Space => self.space_chooses,
            _ => false,
        };
        if !chooses {
            return Response::Ignored;
        }
        let Some(item) = self.visible.get(state.highlighted).copied() else {
            return Response::Consumed;
        };
        if self.items[item].disabled {
            return Response::Consumed;
        }
        state.close();
        match &self.on_select {
            Some(choose) => Response::Message(choose(item)),
            None => Response::Consumed,
        }
    }
}

/// The rows of an open popup.
struct Rows<M> {
    /// The choices.
    items: Rc<Vec<ComboItem>>,
    /// The items shown.
    visible: Rc<Vec<usize>>,
    /// The chosen item.
    selected: Option<usize>,
    /// The state.
    state: ComboHandle,
    /// What choosing sends.
    on_select: Option<Choose<M>>,
    /// The height of a row.
    row_height: f32,
}

impl<M: 'static> Element<M> for Rows<M> {
    /// The rows stacked, each a full row wide.
    fn measure(&mut self, available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        Size::new(
            if available.width.is_finite() {
                available.width
            } else {
                0.0
            },
            self.visible.len() as f32 * self.row_height,
        )
    }

    /// Paints the rows in sight and registers a region for each.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let theme = cx.theme;
        let palette = theme.palette;
        let font = theme.body();
        let clip = cx.clip();
        let first = (((clip.top() - bounds.top()) / self.row_height)
            .floor()
            .max(0.0)) as usize;
        let last = ((((clip.bottom() - bounds.top()) / self.row_height)
            .ceil()
            .max(0.0)) as usize)
            .min(self.visible.len());
        let highlighted = self.state.borrow().highlighted;
        for position in first..last {
            let item_index = self.visible[position];
            let item = &self.items[item_index];
            let rect = Rect::from_xywh(
                bounds.left(),
                bounds.top() + position as f32 * self.row_height,
                bounds.width(),
                self.row_height,
            );
            let state = self.state.clone();
            let hover_state = self.state.clone();
            let choose = self.on_select.clone();
            let behavior = Behavior {
                click: (!item.disabled).then(|| {
                    Rc::new(move |_| {
                        state.borrow_mut().close();
                        choose.as_ref().map(|choose| choose(item_index))
                    })
                        as crate::behavior::Handler<crate::input::PointerEvent, M>
                }),
                hover: Some(Rc::new(move |over| {
                    if over {
                        hover_state.borrow_mut().highlighted = position;
                    }
                    None
                })),
                cursor: Some(CursorShape::Arrow),
                ..Behavior::default()
            };
            let interaction = cx.region(rect, behavior);
            let chosen = self.selected == Some(item_index);
            if chosen {
                cx.rect(
                    rect.inset(1.0),
                    &RectStyle::filled(theme.selection).rounded(theme.metrics.radius),
                );
            }
            if (interaction.hovered || highlighted == position) && !item.disabled {
                cx.rect(
                    rect.inset(1.0),
                    &RectStyle::filled(palette.input_hovered.alpha(if chosen { 0.5 } else { 1.0 }))
                        .rounded(theme.metrics.radius),
                );
            }
            let mut x = rect.left() + 6.0;
            let color = if item.disabled {
                palette.text_disabled
            } else {
                palette.text
            };
            if let Some(glyph) = item.icon {
                let slot = Rect::from_xywh(x, rect.top(), font.line_height, rect.height());
                draw_glyph(cx, slot, glyph, font.size + 1.0, palette.text_secondary);
                x += font.line_height + 4.0;
            }
            let label = cx.text.truncate(&item.label, font, rect.right() - x - 6.0);
            draw_text_at(cx, x, rect, &label, font, color);
        }
    }
}

/// The popup of an open combo box.
struct ComboList<M> {
    /// The name of the box.
    id: FocusId,
    /// The state.
    state: ComboHandle,
    /// The choices.
    items: Rc<Vec<ComboItem>>,
    /// The items shown.
    visible: Rc<Vec<usize>>,
    /// The chosen item.
    selected: Option<usize>,
    /// What choosing sends.
    on_select: Option<Choose<M>>,
    /// Whether there is a search field.
    searchable: bool,
}

impl<M: 'static> ComboList<M> {
    /// The height of a row of the list.
    fn row_height(theme: &crate::theme::Theme) -> f32 {
        theme.line_height(theme.type_scale.body) + 4.0
    }

    /// The height of the list of rows.
    fn rows_height(&self, row_height: f32) -> f32 {
        self.visible.len().clamp(1, MAX_ROWS) as f32 * row_height
    }

    /// The keyboard handler of the popup.
    fn keys(&self, row_height: f32) -> Rc<PopupKeys<M>> {
        Rc::new(PopupKeys {
            state: self.state.clone(),
            items: self.items.clone(),
            visible: self.visible.clone(),
            on_select: self.on_select.clone(),
            row_height,
            space_chooses: !self.searchable,
        })
    }
}

impl<M: 'static> Element<M> for ComboList<M> {
    /// Wide enough for the longest label, tall enough for the rows shown.
    fn measure(&mut self, _available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let font = cx.theme.body();
        let widest = self
            .visible
            .iter()
            .map(|index| {
                let item = &self.items[*index];
                let icon = item.icon.map_or(0.0, |_| font.line_height + 4.0);
                cx.measure_text(&item.label, font).width + icon
            })
            .fold(0.0, f32::max);
        let row_height = Self::row_height(cx.theme);
        let search = if self.searchable {
            cx.theme.control_height() + POPUP_PADDING
        } else {
            0.0
        };
        Size::new(
            widest + 12.0 + 2.0 * POPUP_PADDING + cx.theme.metrics.scrollbar,
            self.rows_height(row_height) + search + 2.0 * POPUP_PADDING,
        )
    }

    /// Paints the panel, the search field and the rows.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let theme = cx.theme;
        let palette = theme.palette;
        let row_height = Self::row_height(theme);
        cx.rect(
            bounds,
            &RectStyle::filled(palette.panel_background)
                .rounded(theme.metrics.radius)
                .bordered(theme.metrics.border, palette.border),
        );
        let keys = self.keys(row_height);
        let list_keys = keys.clone();
        let list_behavior = Behavior {
            focus: (!self.searchable).then(|| self.id.indexed(1)),
            autofocus: !self.searchable,
            key: (!self.searchable).then(|| {
                Rc::new(move |key: &KeyEvent| list_keys.handle(key))
                    as crate::behavior::Sink<KeyEvent, M>
            }),
            opaque: true,
            ..Behavior::default()
        };
        cx.begin_region(bounds, list_behavior);
        let inner = bounds.inset(POPUP_PADDING);
        let mut top = inner.top();
        if self.searchable {
            let height = theme.control_height();
            let search = field::<M>(self.id.indexed(2), self.state.borrow().filter.clone())
                .placeholder("Search")
                .autofocus();
            let field_keys = keys.clone();
            let mut element = patched(search, move |behavior: &mut Behavior<M>| {
                let inner_key = behavior.key.take();
                behavior.key = Some(Rc::new(move |key: &KeyEvent| {
                    match field_keys.handle(key) {
                        Response::Ignored => inner_key
                            .as_ref()
                            .map_or(Response::Ignored, |handler| handler(key)),
                        handled => handled,
                    }
                }));
            });
            element.paint(
                Rect::from_xywh(inner.left(), top, inner.width(), height),
                cx,
            );
            top += height + POPUP_PADDING;
        }
        let rows = Rows {
            items: self.items.clone(),
            visible: self.visible.clone(),
            selected: self.selected,
            state: self.state.clone(),
            on_select: self.on_select.clone(),
            row_height,
        };
        let height = self.rows_height(row_height);
        let scroll = self.state.borrow().scroll.clone();
        let mut list = scroll_area(scroll, rows).h(height);
        list.paint(
            Rect::from_xywh(inner.left(), top, inner.width(), height),
            cx,
        );
        cx.end_region();
    }
}

impl<M: 'static> Combo<M> {
    /// The behaviour of the closed box.
    fn make_behavior(&mut self) -> Behavior<M> {
        let mut behavior = std::mem::take(&mut self.behavior);
        behavior.cursor = Some(CursorShape::Arrow);
        if self.disabled {
            return behavior;
        }
        behavior.focus = Some(self.id);
        let state = self.state.clone();
        let items = self.items.clone();
        let selected = self.selected;
        behavior.click = Some(Rc::new(move |_| {
            let mut state = state.borrow_mut();
            if state.open {
                state.close();
            } else {
                let at = selected.unwrap_or(0).min(items.len().saturating_sub(1));
                state.open(at);
            }
            None
        }));
        let items = self.items.clone();
        let choose = self.on_select.clone();
        let selected = self.selected;
        behavior.key = Some(Rc::new(move |key: &KeyEvent| {
            if !key.pressed {
                return Response::Ignored;
            }
            let all: Vec<usize> = (0..items.len()).collect();
            let from = selected.unwrap_or(0);
            let to = match key.key {
                PhysicalKey::Down | PhysicalKey::Up => {
                    let forward = key.key == PhysicalKey::Down;
                    if selected.is_none() {
                        moved_highlight(&items, &all, 0, PhysicalKey::Home)
                    } else {
                        Some(step_enabled(&items, &all, from, forward))
                    }
                }
                _ => None,
            };
            match (to, &choose) {
                (Some(to), Some(choose)) if Some(to) != selected => Response::Message(choose(to)),
                (Some(_), _) => Response::Consumed,
                _ => Response::Ignored,
            }
        }));
        behavior
    }
}

impl<M: 'static> Element<M> for Combo<M> {
    /// The box's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// A line of text in a frame, as wide as the room offered.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => {
                let font = cx.theme.body();
                let widest = self
                    .items
                    .iter()
                    .map(|item| cx.measure_text(&item.label, font).width)
                    .fold(0.0, f32::max);
                widest + 40.0
            }
        };
        Size::new(width, cx.theme.control_height())
    }

    /// Paints the closed box, and the popup while it is open.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let filter = self.state.borrow().filter_text();
        {
            let mut state = self.state.borrow_mut();
            if state.seen_filter != filter {
                state.seen_filter = filter.clone();
                state.highlighted = 0;
            }
        }
        let behavior = self.make_behavior();
        let interaction = cx.region(bounds, behavior);
        let theme = cx.theme;
        let palette = theme.palette;
        let font = theme.body();
        let open = self.state.borrow().open && !self.disabled;
        let dim = if self.disabled { 0.5 } else { 1.0 };
        paint_frame(
            cx,
            bounds,
            crate::element::Interaction {
                pressed: open,
                ..interaction
            },
            None,
        );
        let pad = theme.metrics.frame_padding;
        let arrow_width = font.line_height;
        let text_right = bounds.right() - pad.right - arrow_width;
        let (label, color) = match self.selected.and_then(|index| self.items.get(index)) {
            Some(item) => (item.label.as_str(), palette.text),
            None => (self.placeholder.as_str(), palette.text_disabled),
        };
        let mut x = bounds.left() + pad.left;
        if let Some(glyph) = self
            .selected
            .and_then(|index| self.items.get(index))
            .and_then(|item| item.icon)
        {
            let slot = Rect::from_xywh(x, bounds.top(), font.line_height, bounds.height());
            draw_glyph(
                cx,
                slot,
                glyph,
                font.size + 1.0,
                palette.text_secondary.alpha(dim),
            );
            x += font.line_height + 4.0;
        }
        let fitted = cx.text.truncate(label, font, (text_right - x).max(0.0));
        draw_text_at(cx, x, bounds, &fitted, font, color.alpha(dim));
        let chevron = Rect::from_xywh(
            bounds.right() - pad.right - arrow_width,
            centered_y(bounds, arrow_width),
            arrow_width,
            arrow_width,
        );
        draw_glyph(
            cx,
            chevron,
            if open { icons::UP } else { icons::DOWN },
            font.size,
            palette.text_secondary.alpha(dim),
        );
        if !open {
            return;
        }
        let visible = Rc::new(filter_items(&self.items, &filter));
        {
            let mut state = self.state.borrow_mut();
            state.highlighted = state.highlighted.min(visible.len().saturating_sub(1));
        }
        let mut list = ComboList {
            id: self.id,
            state: self.state.clone(),
            items: self.items.clone(),
            visible,
            selected: self.selected,
            on_select: self.on_select.clone(),
            searchable: self.searchable,
        };
        let close_state = self.state.clone();
        let dismiss: Dismiss<M> = Rc::new(move || {
            close_state.borrow_mut().close();
            None
        });
        paint_dropdown(cx, &mut list, bounds, Side::Below, bounds.width(), dismiss);
    }
}
