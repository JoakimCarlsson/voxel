//! The tab bar: a strip of tabs with an active one, close buttons, a dirty
//! marker, icons, reordering by drag and scrolling when the tabs do not fit.
//!
//! One widget serves the panels of a dock (where a tab can also be dropped on
//! another group) and the open documents of the editor. A tab bar is named by
//! a `bar` number so that a tab dragged out of it, carried as a [`TabDrag`],
//! can be told from a tab of another bar. The scroll offset survives rebuilds
//! in a [`TabsHandle`] the caller owns.

use std::cell::Cell;
use std::rc::Rc;

use crate::behavior::{Behavior, DragSource, DropTarget, Ghost};
use crate::draw::RectStyle;
use crate::element::{Element, LayoutContext, PaintContext};
use crate::geometry::{Point, Rect, Size};
use crate::icons;
use crate::input::{CursorShape, PointerEvent, Response, WheelEvent};
use crate::style::{Length, Style, Styled};
use crate::text::{FontStyle, TextSystem};
use crate::theme::Theme;

/// The padding before the first thing and after the last thing in a tab.
const PAD: f32 = 8.0;
/// The side of an icon in a tab.
const ICON: f32 = 14.0;
/// The space between an icon and the label.
const ICON_GAP: f32 = 5.0;
/// The side of the slot that holds the close button or the dirty marker.
const SLOT: f32 = 16.0;
/// The space between the label and the slot.
const SLOT_GAP: f32 = 4.0;
/// The width of an overflow scroll button.
const ARROW: f32 = 18.0;
/// The widest a label grows before it is cut short.
const MAX_LABEL: f32 = 200.0;
/// How far an overflow button scrolls the tabs.
const SCROLL_STEP: f32 = 120.0;
/// The height of the line that marks the active tab.
const ACTIVE_LINE: f32 = 2.0;

/// What a tab shows.
#[derive(Clone, Debug, PartialEq)]
pub struct TabItem {
    /// The words.
    pub label: String,
    /// The icon before the label.
    pub icon: Option<char>,
    /// Whether the document has unsaved changes.
    pub dirty: bool,
    /// Whether the tab has a close button.
    pub closable: bool,
    /// What a tooltip says over the tab.
    pub tooltip: Option<String>,
}

impl TabItem {
    /// A closable tab with a label.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            dirty: false,
            closable: true,
            tooltip: None,
        }
    }

    /// The tab with an icon.
    pub fn icon(mut self, icon: char) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The tab marked as having unsaved changes, or not.
    pub fn dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }

    /// The tab with or without a close button.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// The tab with a tooltip.
    pub fn tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
}

/// The payload a dragged tab carries.
#[derive(Clone, Debug, PartialEq)]
pub struct TabDrag {
    /// The tab bar it was picked up from.
    pub bar: u64,
    /// Its position in that bar.
    pub index: usize,
    /// A key the caller named the tab with, such as a panel id.
    pub key: String,
}

/// How far a tab bar is scrolled, and what it knew of its tabs last frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabsState {
    /// How far the tabs are shifted left.
    pub scroll: f32,
    /// The width of all the tabs.
    pub content: f32,
    /// The width of the window the tabs are seen through.
    pub viewport: f32,
    /// The active tab the scroll was last made to show.
    shown: Option<usize>,
}

impl TabsState {
    /// The furthest the tabs scroll.
    pub fn max_scroll(&self) -> f32 {
        (self.content - self.viewport).max(0.0)
    }

    /// Records the extents and holds the scroll between the ends.
    pub fn set_extents(&mut self, viewport: f32, content: f32) {
        self.viewport = viewport;
        self.content = content;
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    /// Scrolls by `delta`; true when it moved.
    pub fn scroll_by(&mut self, delta: f32) -> bool {
        let before = self.scroll;
        self.scroll = (self.scroll + delta).clamp(0.0, self.max_scroll());
        self.scroll != before
    }

    /// Scrolls just far enough to show the span from `start` to `end`, given
    /// from the start of the tabs.
    pub fn reveal(&mut self, start: f32, end: f32) {
        if start < self.scroll {
            self.scroll = start;
        } else if end > self.scroll + self.viewport {
            self.scroll = end - self.viewport;
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }
}

/// The scroll state of one tab bar, shared between the caller and the bar.
pub type TabsHandle = Rc<Cell<TabsState>>;

/// A fresh scroll state.
pub fn tabs_state() -> TabsHandle {
    Rc::new(Cell::new(TabsState::default()))
}

/// The rectangles of tabs of the given widths laid side by side from the left
/// of `viewport`, shifted left by `scroll`.
pub fn tab_rects(widths: &[f32], viewport: Rect, scroll: f32) -> Vec<Rect> {
    let mut left = viewport.left() - scroll;
    widths
        .iter()
        .map(|width| {
            let rect = Rect::from_xywh(left, viewport.top(), *width, viewport.height());
            left += width;
            rect
        })
        .collect()
}

/// The position a tab dropped at `x` is inserted at: the number of tabs whose
/// middle lies left of it.
pub fn insertion_index(rects: &[Rect], x: f32) -> usize {
    rects.iter().filter(|rect| rect.center().x < x).count()
}

/// Where a tab ends up when it is taken from `from` and inserted before the
/// tab at `insertion`, which counts the tab taken.
pub fn reorder_target(from: usize, insertion: usize) -> usize {
    if insertion > from {
        insertion - 1
    } else {
        insertion
    }
}

/// A callback given a tab's position.
type IndexCallback<M> = Rc<dyn Fn(usize) -> M>;
/// A callback given a dropped tab and the position it is inserted at.
type DropCallback<M> = Rc<dyn Fn(&TabDrag, usize) -> M>;
/// A callback given a tab's position and where it was clicked.
type PointCallback<M> = Rc<dyn Fn(usize, Point) -> M>;

/// A strip of tabs.
pub struct TabBar<M> {
    /// The name that tells this bar's tabs from another bar's.
    bar: u64,
    /// The tabs.
    tabs: Vec<TabItem>,
    /// The keys the tabs are named with in a [`TabDrag`]; the labels when empty.
    keys: Vec<String>,
    /// The active tab.
    active: usize,
    /// The scroll state.
    state: TabsHandle,
    /// What selecting a tab sends.
    on_select: Option<IndexCallback<M>>,
    /// What closing a tab sends.
    on_close: Option<IndexCallback<M>>,
    /// What a tab of this bar dropped on it sends, given the old and new place.
    on_reorder: Option<Rc<dyn Fn(usize, usize) -> M>>,
    /// What a tab of any bar dropped on this bar sends.
    on_drop: Option<DropCallback<M>>,
    /// What a secondary click on a tab sends.
    on_secondary: Option<PointCallback<M>>,
    /// Whether tabs can be picked up.
    draggable: bool,
    /// How the bar is sized in its parent.
    style: Style,
}

/// A tab bar named `bar` showing `tabs` with one active.
pub fn tab_bar<M>(bar: u64, tabs: Vec<TabItem>, active: usize, state: TabsHandle) -> TabBar<M> {
    TabBar {
        bar,
        tabs,
        keys: Vec::new(),
        active,
        state,
        on_select: None,
        on_close: None,
        on_reorder: None,
        on_drop: None,
        on_secondary: None,
        draggable: false,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
    }
}

impl<M> TabBar<M> {
    /// Names the tabs with keys that travel in a [`TabDrag`], one per tab.
    pub fn keys(mut self, keys: Vec<String>) -> Self {
        self.keys = keys;
        self
    }

    /// Sends what `build` makes of a tab's position when it is clicked.
    pub fn on_select(mut self, build: impl Fn(usize) -> M + 'static) -> Self {
        self.on_select = Some(Rc::new(build));
        self
    }

    /// Sends what `build` makes of a tab's position when its close button is
    /// clicked.
    pub fn on_close(mut self, build: impl Fn(usize) -> M + 'static) -> Self {
        self.on_close = Some(Rc::new(build));
        self
    }

    /// Lets tabs be dragged to a new place in this bar, sending what `build`
    /// makes of the place the tab was taken from and the place it ends up at.
    pub fn on_reorder(mut self, build: impl Fn(usize, usize) -> M + 'static) -> Self {
        self.draggable = true;
        self.on_reorder = Some(Rc::new(build));
        self
    }

    /// Lets tabs of any bar be dropped on this one, sending what `build` makes
    /// of the tab and the position it would be inserted at.
    pub fn on_drop(mut self, build: impl Fn(&TabDrag, usize) -> M + 'static) -> Self {
        self.on_drop = Some(Rc::new(build));
        self
    }

    /// Lets the tabs be picked up, to be dropped on another bar or a dock.
    pub fn draggable(mut self) -> Self {
        self.draggable = true;
        self
    }

    /// Sends what `build` makes of a tab's position and the pointer when it is
    /// clicked with the secondary button.
    pub fn on_secondary_click(mut self, build: impl Fn(usize, Point) -> M + 'static) -> Self {
        self.on_secondary = Some(Rc::new(build));
        self
    }

    /// Whether a carried tab may be dropped on this bar.
    fn accepts(&self, drag: &TabDrag) -> bool {
        self.on_drop.is_some() || (self.on_reorder.is_some() && drag.bar == self.bar)
    }

    /// The font of the labels.
    fn font(theme: &Theme) -> FontStyle {
        theme.body()
    }
}

/// The width of every tab of a bar in a theme.
pub fn tab_widths(tabs: &[TabItem], text: &mut TextSystem, theme: &Theme) -> Vec<f32> {
    let font = theme.body();
    tabs.iter()
        .map(|tab| {
            let label = text.truncate(&tab.label, font, MAX_LABEL);
            tab_width(tab, text.measure(&label, font).width)
        })
        .collect()
}

/// The width of a tab with a label of `label` pixels.
fn tab_width(tab: &TabItem, label: f32) -> f32 {
    let icon = if tab.icon.is_some() {
        ICON + ICON_GAP
    } else {
        0.0
    };
    let slot = if tab.closable || tab.dirty {
        SLOT_GAP + SLOT
    } else {
        0.0
    };
    PAD + icon + label + slot + PAD * 0.5
}

impl<M> Styled for TabBar<M> {
    /// How the bar is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// What painting one tab needs besides the tab.
struct TabPaint {
    /// Where the tab is.
    rect: Rect,
    /// Whether it is the active tab.
    active: bool,
    /// Whether it is being carried.
    carried: bool,
    /// The label, cut to fit.
    label: String,
}

impl<M: 'static> TabBar<M> {
    /// The behaviour of the tab at `index`.
    fn tab_behavior(&self, index: usize) -> Behavior<M> {
        let tab = &self.tabs[index];
        let select = self.on_select.clone();
        let secondary = self.on_secondary.clone();
        let mut behavior = Behavior {
            click: select.map(|select| {
                Rc::new(move |_: PointerEvent| Some(select(index)))
                    as crate::behavior::Handler<_, _>
            }),
            secondary_click: secondary.map(|secondary| {
                Rc::new(move |event: PointerEvent| Some(secondary(index, event.position)))
                    as crate::behavior::Handler<_, _>
            }),
            tooltip: tab.tooltip.as_deref().map(Rc::from),
            cursor: Some(CursorShape::Arrow),
            ..Behavior::default()
        };
        if self.draggable {
            let mut ghost = Ghost::label(tab.label.clone());
            if let Some(icon) = tab.icon {
                ghost = ghost.with_icon(icon);
            }
            behavior.drag_source = Some(DragSource {
                payload: Rc::new(TabDrag {
                    bar: self.bar,
                    index,
                    key: self
                        .keys
                        .get(index)
                        .cloned()
                        .unwrap_or_else(|| tab.label.clone()),
                }),
                ghost,
            });
        }
        behavior
    }

    /// Paints one tab and registers its regions.
    fn paint_tab(&self, cx: &mut PaintContext<'_, M>, index: usize, paint: &TabPaint) {
        let tab = &self.tabs[index];
        let palette = cx.theme.palette;
        let accent = cx.theme.accent;
        let font = Self::font(cx.theme);
        let rect = paint.rect;
        let interaction = cx.begin_region(rect, self.tab_behavior(index));
        let dim = if paint.carried { 0.45 } else { 1.0 };
        let background = if paint.active {
            Some(palette.active_tab)
        } else if interaction.hovered {
            Some(palette.input_hovered)
        } else {
            None
        };
        if let Some(color) = background {
            cx.fill_rect(rect, color.alpha(dim));
        }
        if paint.active {
            cx.fill_rect(
                Rect::from_xywh(rect.left(), rect.top(), rect.width(), ACTIVE_LINE),
                accent.alpha(dim),
            );
        }
        let text_color = if paint.active || interaction.hovered {
            palette.text
        } else {
            palette.text_secondary
        }
        .alpha(dim);
        let mut x = rect.left() + PAD;
        if let Some(icon) = tab.icon {
            let style = cx.theme.icon_font(ICON).with_line_height(ICON);
            let top = rect.top() + (rect.height() - ICON) * 0.5;
            let color = if paint.active { accent } else { text_color };
            cx.draw_text(
                Point::new(x, top),
                &icon.to_string(),
                style,
                color.alpha(dim),
            );
            x += ICON + ICON_GAP;
        }
        let top = rect.top() + (rect.height() - font.line_height) * 0.5 + 0.5;
        cx.draw_text(Point::new(x, top), &paint.label, font, text_color);
        if tab.closable || tab.dirty {
            let show_close = interaction.hovered || (paint.active && !tab.dirty);
            self.paint_slot(cx, index, rect, show_close, dim);
        }
        cx.end_region();
    }

    /// Paints the close button or dirty marker at the end of a tab.
    fn paint_slot(
        &self,
        cx: &mut PaintContext<'_, M>,
        index: usize,
        rect: Rect,
        show_close: bool,
        dim: f32,
    ) {
        let tab = &self.tabs[index];
        let palette = cx.theme.palette;
        let slot = Rect::from_xywh(
            rect.right() - PAD * 0.5 - SLOT,
            rect.top() + (rect.height() - SLOT) * 0.5,
            SLOT,
            SLOT,
        );
        let can_close = tab.closable && (show_close || !tab.dirty);
        let hovered = if can_close {
            let close = self.on_close.clone();
            let interaction = cx.region(
                slot,
                Behavior {
                    click: close.map(|close| {
                        Rc::new(move |_: PointerEvent| Some(close(index)))
                            as crate::behavior::Handler<_, _>
                    }),
                    tooltip: Some(Rc::from("Close")),
                    cursor: Some(CursorShape::Arrow),
                    ..Behavior::default()
                },
            );
            interaction.hovered
        } else {
            false
        };
        let show_marker = tab.dirty && !(tab.closable && show_close);
        if hovered {
            cx.rect(
                slot,
                &RectStyle::filled(palette.input_active).rounded(cx.theme.metrics.radius),
            );
        }
        if show_marker {
            cx.circle(slot.center(), 3.5, cx.theme.accent.alpha(dim));
        } else if can_close && (show_close || hovered) {
            let style = cx.theme.icon_font(12.0).with_line_height(12.0);
            let color = if hovered {
                palette.text
            } else {
                palette.text_secondary
            };
            let origin = Point::new(slot.left() + (SLOT - 12.0) * 0.5, slot.top() + 2.0);
            cx.draw_text(origin, &icons::CLOSE.to_string(), style, color.alpha(dim));
        }
    }

    /// Paints an overflow button and registers it.
    fn paint_arrow(&self, cx: &mut PaintContext<'_, M>, rect: Rect, glyph: char, step: f32) {
        let state = self.state.clone();
        let palette = cx.theme.palette;
        let interaction = cx.region(
            rect,
            Behavior {
                click: Some(Rc::new(move |_| {
                    let mut now = state.get();
                    now.scroll_by(step);
                    state.set(now);
                    None
                })),
                cursor: Some(CursorShape::Arrow),
                ..Behavior::default()
            },
        );
        let fill = if interaction.pressed {
            palette.input_active
        } else if interaction.hovered {
            palette.input_hovered
        } else {
            palette.title_bar
        };
        cx.fill_rect(rect, fill);
        let style = cx.theme.icon_font(12.0).with_line_height(12.0);
        let origin = Point::new(
            rect.left() + (rect.width() - 12.0) * 0.5,
            rect.top() + (rect.height() - 12.0) * 0.5,
        );
        cx.draw_text(origin, &glyph.to_string(), style, palette.text_secondary);
    }

    /// The behaviour of the whole bar: scrolling and receiving dropped tabs.
    fn bar_behavior(&self, rects: Rc<Vec<Rect>>) -> Behavior<M> {
        let state = self.state.clone();
        let wheel = move |event: &WheelEvent| {
            let mut now = state.get();
            let moved = now.scroll_by(-event.delta.y - event.delta.x);
            state.set(now);
            if moved {
                Response::Consumed
            } else {
                Response::Ignored
            }
        };
        let mut behavior = Behavior {
            wheel: Some(Rc::new(wheel)),
            ..Behavior::default()
        };
        let bar = self.bar;
        let reorder = self.on_reorder.clone();
        let drop = self.on_drop.clone();
        if reorder.is_some() || drop.is_some() {
            let accepts_all = drop.is_some();
            let accepts = Rc::new(move |payload: &dyn std::any::Any| {
                payload
                    .downcast_ref::<TabDrag>()
                    .is_some_and(|drag| accepts_all || drag.bar == bar)
            });
            let on_drop = Rc::new(move |payload: &dyn std::any::Any, at: Point| {
                let drag = payload.downcast_ref::<TabDrag>()?;
                let insertion = insertion_index(&rects, at.x);
                if let Some(drop) = &drop {
                    return Some(drop(drag, insertion));
                }
                let reorder = reorder.as_ref()?;
                let target = reorder_target(drag.index, insertion);
                (target != drag.index).then(|| reorder(drag.index, target))
            });
            behavior.drop_target = Some(DropTarget { accepts, on_drop });
        }
        behavior
    }

    /// Paints the line that shows where a carried tab would be inserted.
    fn paint_insertion(&self, cx: &mut PaintContext<'_, M>, bar: Rect, rects: &[Rect]) {
        let Some(drag) = cx.carried::<TabDrag>().cloned() else {
            return;
        };
        let Some(pointer) = cx.pointer() else {
            return;
        };
        if !self.accepts(&drag) || !bar.contains(pointer) {
            return;
        }
        let insertion = insertion_index(rects, pointer.x);
        if self.on_drop.is_none() && reorder_target(drag.index, insertion) == drag.index {
            return;
        }
        let x = match rects.get(insertion) {
            Some(rect) => rect.left(),
            None => rects.last().map_or(bar.left(), Rect::right),
        };
        let x = x.clamp(bar.left(), bar.right() - 2.0);
        cx.fill_rect(
            Rect::from_xywh(x - 1.0, bar.top() + 2.0, 2.0, bar.height() - 4.0),
            cx.theme.accent,
        );
    }
}

impl<M: 'static> Element<M> for TabBar<M> {
    /// The bar's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The room offered across and the height of a control.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => tab_widths(&self.tabs, cx.text, cx.theme).iter().sum(),
        };
        Size::new(width, cx.theme.control_height())
    }

    /// Paints the strip, the tabs and the overflow buttons.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let palette = cx.theme.palette;
        let font = Self::font(cx.theme);
        cx.fill_rect(bounds, palette.title_bar);
        let labels: Vec<String> = self
            .tabs
            .clone()
            .iter()
            .map(|tab| cx.text.truncate(&tab.label, font, MAX_LABEL))
            .collect();
        let widths: Vec<f32> = self
            .tabs
            .iter()
            .zip(&labels)
            .map(|(tab, label)| tab_width(tab, cx.measure_text(label, font).width))
            .collect();
        let total: f32 = widths.iter().sum();
        let overflow = total > bounds.width();
        let viewport = if overflow {
            Rect::from_xywh(
                bounds.left() + ARROW,
                bounds.top(),
                (bounds.width() - ARROW * 2.0).max(0.0),
                bounds.height(),
            )
        } else {
            bounds
        };
        let mut state = self.state.get();
        state.set_extents(viewport.width(), total);
        let active = self.active.min(self.tabs.len().saturating_sub(1));
        if state.shown != Some(active) && !self.tabs.is_empty() {
            let before: f32 = widths[..active].iter().sum();
            state.reveal(before, before + widths[active]);
            state.shown = Some(active);
        }
        self.state.set(state);

        let rects = tab_rects(&widths, viewport, state.scroll);
        let shared = Rc::new(rects.clone());
        cx.begin_region(bounds, self.bar_behavior(shared));
        let carried = cx.carried::<TabDrag>().cloned();
        cx.with_clip(viewport, |cx| {
            for (index, rect) in rects.iter().enumerate() {
                if !rect.overlaps(&viewport) {
                    continue;
                }
                let is_carried = carried
                    .as_ref()
                    .is_some_and(|drag| drag.bar == self.bar && drag.index == index);
                let paint = TabPaint {
                    rect: *rect,
                    active: index == active,
                    carried: is_carried,
                    label: labels[index].clone(),
                };
                self.paint_tab(cx, index, &paint);
            }
            self.paint_insertion(cx, viewport, &rects);
        });
        if overflow {
            let left = Rect::from_xywh(bounds.left(), bounds.top(), ARROW, bounds.height());
            let right =
                Rect::from_xywh(bounds.right() - ARROW, bounds.top(), ARROW, bounds.height());
            self.paint_arrow(cx, left, icons::CHEVRON_LEFT, -SCROLL_STEP);
            self.paint_arrow(cx, right, icons::CHEVRON_RIGHT, SCROLL_STEP);
        }
        cx.end_region();
        cx.fill_rect(
            Rect::from_xywh(
                bounds.left(),
                bounds.bottom() - cx.theme.metrics.border,
                bounds.width(),
                cx.theme.metrics.border,
            ),
            palette.border,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tabs sit side by side from the viewport's left, shifted by the scroll.
    #[test]
    fn rects_follow_the_scroll() {
        let viewport = Rect::from_xywh(10.0, 0.0, 100.0, 24.0);
        let rects = tab_rects(&[40.0, 50.0], viewport, 15.0);
        assert_eq!(rects[0], Rect::from_xywh(-5.0, 0.0, 40.0, 24.0));
        assert_eq!(rects[1], Rect::from_xywh(35.0, 0.0, 50.0, 24.0));
    }

    /// A drop lands before the first tab whose middle is to the right.
    #[test]
    fn insertion_counts_middles() {
        let rects = tab_rects(
            &[40.0, 40.0, 40.0],
            Rect::from_xywh(0.0, 0.0, 200.0, 24.0),
            0.0,
        );
        assert_eq!(insertion_index(&rects, 5.0), 0);
        assert_eq!(insertion_index(&rects, 25.0), 1);
        assert_eq!(insertion_index(&rects, 65.0), 2);
        assert_eq!(insertion_index(&rects, 500.0), 3);
    }

    /// Taking a tab out shifts later insertion points down by one.
    #[test]
    fn reorder_accounts_for_the_tab_taken() {
        assert_eq!(reorder_target(1, 0), 0);
        assert_eq!(reorder_target(1, 1), 1);
        assert_eq!(reorder_target(1, 2), 1);
        assert_eq!(reorder_target(1, 3), 2);
        assert_eq!(reorder_target(0, 3), 2);
    }

    /// Revealing a span scrolls the least that shows it, within the ends.
    #[test]
    fn reveal_scrolls_minimally() {
        let mut state = TabsState::default();
        state.set_extents(100.0, 300.0);
        state.reveal(150.0, 220.0);
        assert_eq!(state.scroll, 120.0);
        state.reveal(130.0, 160.0);
        assert_eq!(state.scroll, 120.0);
        state.reveal(10.0, 40.0);
        assert_eq!(state.scroll, 10.0);
        state.reveal(280.0, 400.0);
        assert_eq!(state.scroll, 200.0);
    }

    /// Scrolling stops at both ends and reports whether it moved.
    #[test]
    fn scroll_clamps() {
        let mut state = TabsState::default();
        state.set_extents(100.0, 150.0);
        assert!(state.scroll_by(30.0));
        assert!(state.scroll_by(100.0));
        assert_eq!(state.scroll, 50.0);
        assert!(!state.scroll_by(10.0));
        assert!(state.scroll_by(-500.0));
        assert_eq!(state.scroll, 0.0);
    }
}
