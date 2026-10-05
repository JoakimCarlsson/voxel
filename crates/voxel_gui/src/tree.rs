//! Tree rows and the keyboard-driven list that holds them, the replacement of
//! `TreeNodeEx` rows in the hierarchy, project and profiler panels.
//!
//! A [`TreeRow`] is one visible row: indented by its depth, with a disclosure
//! arrow when it has children, an icon, a label, badges against the right
//! edge and an inline rename field in place of the label. The panel decides
//! what the row means by the messages it asks for: a click reports the
//! modifiers held so a [`TreeSelection`](crate::TreeSelection) can extend a
//! range, the arrow reports the open state it wants, and a row can be a drag
//! source or a drop target with three zones: before the row, inside it and
//! after it. A [`RowList`] holds the rows in a scroll area, builds only those
//! in sight and hands keys to the panel.

use std::any::Any;
use std::rc::Rc;

use crate::behavior::{Accepts, Behavior, DropTarget, Interactive};
use crate::color::Rgba;
use crate::controls::{disclosure_glyph, row_height as list_row_height};
use crate::div::{Div, v_flex};
use crate::draw::RectStyle;
use crate::element::{Element, IntoElement, LayoutContext, PaintContext};
use crate::field::{FieldHandle, field};
use crate::geometry::{Point, Rect, Size};
use crate::input::{CursorShape, FocusId, KeyEvent, Modifiers, PointerEvent, Response};
use crate::label::Tone;
use crate::paint_kit::{centered_y, draw_glyph, draw_text_at};
use crate::scroll::{ScrollArea, ScrollHandle, scroll_area};
use crate::style::{Length, Style, Styled};
use crate::virtual_list::virtual_list;

/// The width of the disclosure arrow's slot.
const ARROW: f32 = 16.0;

/// The height of a tree row in a theme.
pub fn tree_row_height(theme: &crate::theme::Theme) -> f32 {
    list_row_height(theme)
}

/// Where on a row a drop lands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RowZone {
    /// In the gap above the row.
    Before,
    /// On the row, as its child.
    Inside,
    /// In the gap below the row.
    After,
}

/// Which zones of a row accept a drop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RowZones {
    /// The gap above.
    pub before: bool,
    /// The row itself.
    pub inside: bool,
    /// The gap below.
    pub after: bool,
}

impl RowZones {
    /// All three zones.
    pub const ALL: Self = Self {
        before: true,
        inside: true,
        after: true,
    };

    /// Only the row itself.
    pub const INSIDE: Self = Self {
        before: false,
        inside: true,
        after: false,
    };

    /// Only the gaps around the row.
    pub const GAPS: Self = Self {
        before: true,
        inside: false,
        after: true,
    };
}

/// The zone of a row that a point `fraction` of the way down it falls in: the
/// top quarter is before and the bottom quarter after when the row can take
/// them, the rest is inside; without inside the halves are before and after.
/// None when the zone found does not accept a drop.
pub fn row_zone(fraction: f32, zones: RowZones) -> Option<RowZone> {
    let zone = if zones.inside {
        if fraction < 0.25 && zones.before {
            RowZone::Before
        } else if fraction > 0.75 && zones.after {
            RowZone::After
        } else {
            RowZone::Inside
        }
    } else if fraction < 0.5 && zones.before {
        RowZone::Before
    } else if zones.after {
        RowZone::After
    } else if zones.before {
        RowZone::Before
    } else {
        return None;
    };
    Some(zone)
}

/// What a dropped payload and its zone make of a message.
type DropHandler<M> = Rc<dyn Fn(&dyn Any, RowZone) -> Option<M>>;

/// What dropping on a row does.
struct TreeDrop<M> {
    /// Whether a payload may be dropped.
    accepts: Accepts,
    /// What dropping sends, given the payload and the zone.
    handle: DropHandler<M>,
    /// The zones that take a drop.
    zones: RowZones,
}

/// The inline rename field of a row.
struct Rename<M> {
    /// The name of the field.
    id: FocusId,
    /// The text being edited.
    state: FieldHandle,
    /// What Enter, or losing focus, sends.
    commit: Rc<dyn Fn(&str) -> M>,
    /// What Escape sends.
    cancel: Rc<dyn Fn() -> M>,
}

/// A callback given the open state a row asks for and the modifiers held.
type OnToggle<M> = Rc<dyn Fn(bool, Modifiers) -> M>;

/// One row of a tree.
pub struct TreeRow<M> {
    /// How many ancestors the row has.
    depth: usize,
    /// The words.
    label: String,
    /// The icon after the arrow.
    icon: Option<char>,
    /// The colour of the icon.
    icon_color: Option<Rgba>,
    /// Whether the row has children, and whether they are shown.
    branch: Option<bool>,
    /// Whether the row is selected.
    selected: bool,
    /// Whether the keyboard cursor is on the row.
    cursor: bool,
    /// The tone of the label.
    tone: Tone,
    /// Items against the right edge, first added rightmost.
    badges: Vec<Box<dyn Element<M>>>,
    /// The rename field, while the row is being renamed.
    rename: Option<Rename<M>>,
    /// What the arrow sends.
    on_toggle: Option<OnToggle<M>>,
    /// What dropping on the row does.
    drop: Option<TreeDrop<M>>,
    /// Whether the row is only the label part of a table row.
    cell: bool,
    /// The height of the row, if not the theme's.
    height: Option<f32>,
    /// How the row is sized in its parent.
    style: Style,
    /// What the row does with input.
    behavior: Behavior<M>,
}

/// A row at `depth` labelled `label`, a leaf until made a [`TreeRow::branch`].
pub fn tree_row<M>(depth: usize, label: impl Into<String>) -> TreeRow<M> {
    TreeRow {
        depth,
        label: label.into(),
        icon: None,
        icon_color: None,
        branch: None,
        selected: false,
        cursor: false,
        tone: Tone::Primary,
        badges: Vec::new(),
        rename: None,
        on_toggle: None,
        drop: None,
        cell: false,
        height: None,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
        behavior: Behavior::default(),
    }
}

impl<M> TreeRow<M> {
    /// Gives the row a disclosure arrow, pointing down while `open`.
    pub fn branch(mut self, open: bool) -> Self {
        self.branch = Some(open);
        self
    }

    /// Puts an icon after the arrow.
    pub fn icon(mut self, glyph: char) -> Self {
        self.icon = Some(glyph);
        self
    }

    /// Draws the icon in a colour.
    pub fn icon_color(mut self, color: Rgba) -> Self {
        self.icon_color = Some(color);
        self
    }

    /// Draws the row selected.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Draws the keyboard cursor on the row.
    pub fn cursor(mut self, cursor: bool) -> Self {
        self.cursor = cursor;
        self
    }

    /// Takes the colour of a tone for the label.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Adds an item against the right edge; the first added is the rightmost.
    pub fn badge(mut self, item: impl IntoElement<M>) -> Self {
        self.badges.push(item.into_element());
        self
    }

    /// Makes the row only the label part of a table row: no background and no
    /// region of its own, only the arrow reacts.
    pub fn cell(mut self) -> Self {
        self.cell = true;
        self
    }

    /// Makes the row `height` tall.
    pub fn row_height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Shows a text field named `id` over `state` in place of the label. Enter
    /// or losing focus sends what `commit` makes of the text, Escape what
    /// `cancel` makes.
    pub fn rename(
        mut self,
        id: FocusId,
        state: FieldHandle,
        commit: impl Fn(&str) -> M + 'static,
        cancel: impl Fn() -> M + 'static,
    ) -> Self {
        self.rename = Some(Rename {
            id,
            state,
            commit: Rc::new(commit),
            cancel: Rc::new(cancel),
        });
        self
    }

    /// Sends what `build` makes of the open state the arrow asks for and the
    /// modifiers held.
    pub fn on_toggle(mut self, build: impl Fn(bool, Modifiers) -> M + 'static) -> Self {
        self.on_toggle = Some(Rc::new(build));
        self
    }

    /// Lets the row take a dropped `P` in `zones` when `accepts` allows it,
    /// sending what `handle` makes of it and of the zone it fell in.
    pub fn on_drop<P: 'static>(
        mut self,
        zones: RowZones,
        accepts: impl Fn(&P) -> bool + 'static,
        handle: impl Fn(&P, RowZone) -> M + 'static,
    ) -> Self {
        self.drop = Some(TreeDrop {
            accepts: Rc::new(move |payload| payload.downcast_ref::<P>().is_some_and(&accepts)),
            handle: Rc::new(move |payload, zone| {
                payload
                    .downcast_ref::<P>()
                    .map(|payload| handle(payload, zone))
            }),
            zones,
        });
        self
    }
}

impl<M> Styled for TreeRow<M> {
    /// How the row is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Interactive<M> for TreeRow<M> {
    /// What the row does with input.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

impl<M: 'static> TreeRow<M> {
    /// The behaviour of the row's region, with its drop target made.
    fn row_behavior(&mut self, bounds: Rect) -> Behavior<M> {
        let mut behavior = std::mem::take(&mut self.behavior);
        behavior.cursor.get_or_insert(CursorShape::Arrow);
        if let Some(drop) = self.drop.take() {
            let handle = drop.handle;
            let zones = drop.zones;
            behavior.drop_target = Some(DropTarget {
                accepts: drop.accepts,
                on_drop: Rc::new(move |payload, at: Point| {
                    let fraction = (at.y - bounds.top()) / bounds.height().max(1.0);
                    row_zone(fraction, zones).and_then(|zone| handle(payload, zone))
                }),
            });
        }
        behavior
    }
}

impl<M: 'static> Element<M> for TreeRow<M> {
    /// The row's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// One row tall, as wide as the room offered.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let height = self.height.unwrap_or_else(|| tree_row_height(cx.theme));
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => {
                let font = cx.theme.body();
                self.depth as f32 * cx.theme.metrics.indent
                    + ARROW
                    + cx.measure_text(&self.label, font).width
                    + 12.0
            }
        };
        Size::new(width, height)
    }

    /// Paints the row's fill, arrow, icon, label or rename field, and badges.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let theme = cx.theme;
        let palette = theme.palette;
        let font = theme.body();
        let radius = theme.metrics.radius;
        let zones = self.drop.as_ref().map(|drop| drop.zones);
        let interaction = if self.cell {
            cx.begin_region(bounds, Behavior::default())
        } else {
            let behavior = self.row_behavior(bounds);
            cx.begin_region(bounds, behavior)
        };
        if !self.cell {
            if self.selected {
                cx.rect(bounds, &RectStyle::filled(theme.selection).rounded(radius));
            }
            if interaction.hovered || interaction.pressed {
                let alpha = if self.selected { 0.45 } else { 0.8 };
                cx.rect(
                    bounds,
                    &RectStyle::filled(palette.input_hovered.alpha(alpha)).rounded(radius),
                );
            }
            if self.cursor {
                cx.rect(
                    bounds,
                    &RectStyle::filled(Rgba::TRANSPARENT)
                        .rounded(radius)
                        .bordered(1.0, theme.accent.alpha(0.8)),
                );
            }
            if interaction.drop_hovered
                && let (Some(point), Some(zones)) = (cx.pointer(), zones)
            {
                let fraction = (point.y - bounds.top()) / bounds.height().max(1.0);
                paint_drop_hint(cx, bounds, row_zone(fraction, zones));
            }
        }

        let mut x = bounds.left() + 4.0 + self.depth as f32 * theme.metrics.indent;
        if let Some(open) = self.branch {
            let slot = Rect::from_xywh(x, bounds.top(), ARROW, bounds.height());
            let toggle = self.on_toggle.clone();
            let behavior = Behavior {
                click: toggle.map(|toggle| {
                    Rc::new(move |event: PointerEvent| Some(toggle(!open, event.modifiers)))
                        as crate::behavior::Handler<PointerEvent, M>
                }),
                cursor: Some(CursorShape::Arrow),
                ..Behavior::default()
            };
            let arrow = cx.region(slot, behavior);
            let color = if arrow.hovered {
                palette.text
            } else {
                palette.text_secondary
            };
            draw_glyph(cx, slot, disclosure_glyph(open), 12.0, color);
        }
        x += ARROW;
        if let Some(glyph) = self.icon {
            let slot = Rect::from_xywh(x, bounds.top(), font.line_height, bounds.height());
            let color = self.icon_color.unwrap_or(palette.text_secondary);
            draw_glyph(cx, slot, glyph, font.size + 1.0, color);
            x += font.line_height + 4.0;
        }
        let mut right = bounds.right() - 4.0;
        for badge in &mut self.badges {
            let size = badge.measure(Size::UNBOUNDED, &mut cx.layout());
            let rect = Rect::new(
                Point::new(right - size.width, centered_y(bounds, size.height)),
                size,
            );
            badge.paint(rect, cx);
            right -= size.width + 4.0;
        }
        if let Some(rename) = self.rename.take() {
            let area = Rect::from_xywh(
                x - 4.0,
                bounds.top() - 1.0,
                (right - x + 4.0).max(40.0),
                bounds.height() + 2.0,
            );
            let commit = rename.commit;
            let cancel = rename.cancel;
            let mut input = field::<M>(rename.id, rename.state)
                .autofocus()
                .on_commit(move |text| commit(text))
                .on_cancel(move || cancel());
            input.paint(area, cx);
        } else {
            let color = self.tone.color(theme);
            let label = cx
                .text
                .truncate(&self.label, font, (right - x - 4.0).max(0.0));
            draw_text_at(cx, x, bounds, &label, font, color);
        }
        cx.end_region();
    }
}

/// Paints where a drop would land on a row.
fn paint_drop_hint<M>(cx: &mut PaintContext<'_, M>, bounds: Rect, zone: Option<RowZone>) {
    let accent = cx.theme.accent;
    let radius = cx.theme.metrics.radius;
    match zone {
        Some(RowZone::Before) => {
            cx.fill_rect(
                Rect::from_xywh(bounds.left(), bounds.top() - 1.0, bounds.width(), 2.0),
                accent,
            );
        }
        Some(RowZone::After) => {
            cx.fill_rect(
                Rect::from_xywh(bounds.left(), bounds.bottom() - 1.0, bounds.width(), 2.0),
                accent,
            );
        }
        Some(RowZone::Inside) => {
            cx.rect(
                bounds,
                &RectStyle::filled(accent.alpha(0.18))
                    .rounded(radius)
                    .bordered(1.0, accent),
            );
        }
        None => {}
    }
}

/// What handles a key in a list.
type OnKey<M> = Rc<dyn Fn(&KeyEvent) -> Option<M>>;
/// What a click on the empty part of a list sends.
type OnPointer<M> = Rc<dyn Fn(&PointerEvent) -> M>;
/// What builds the element of a row.
type BuildRow<M> = Box<dyn FnMut(usize) -> Box<dyn Element<M>>>;

/// A scrolling list of fixed-height rows that takes keyboard focus.
pub struct RowList<M> {
    /// The name of the list for keyboard focus.
    id: FocusId,
    /// The scroll state, shared with the caller.
    scroll: ScrollHandle,
    /// How many rows there are.
    count: usize,
    /// The height of a row.
    row_height: f32,
    /// Builds the element of a row; taken when the list is built.
    build: Option<BuildRow<M>>,
    /// What keys send.
    on_key: Option<OnKey<M>>,
    /// What a click on the empty part sends.
    on_background: Option<OnPointer<M>>,
    /// What a secondary click on the empty part sends.
    on_context: Option<OnPointer<M>>,
    /// How the list is sized in its parent.
    style: Style,
    /// The scroll area around the rows, built on first use.
    inner: Option<ScrollArea<M>>,
}

/// A list of `count` rows of `row_height` pixels, each built by `build` when
/// it is in sight, scrolled by `scroll`.
pub fn row_list<M, E>(
    id: FocusId,
    scroll: ScrollHandle,
    count: usize,
    row_height: f32,
    mut build: impl FnMut(usize) -> E + 'static,
) -> RowList<M>
where
    E: IntoElement<M>,
{
    RowList {
        id,
        scroll,
        count,
        row_height,
        build: Some(Box::new(move |index| build(index).into_element())),
        on_key: None,
        on_background: None,
        on_context: None,
        style: Style {
            width: Length::Full,
            height: Length::Full,
            ..Style::default()
        },
        inner: None,
    }
}

impl<M> RowList<M> {
    /// Offers keys to `handle` while the list has keyboard focus; it answers
    /// the message a key sends, or none to leave the key to others.
    pub fn on_key(mut self, handle: impl Fn(&KeyEvent) -> Option<M> + 'static) -> Self {
        self.on_key = Some(Rc::new(handle));
        self
    }

    /// Sends what `build` makes of a click on the empty part of the list.
    pub fn on_background_click(mut self, build: impl Fn(&PointerEvent) -> M + 'static) -> Self {
        self.on_background = Some(Rc::new(build));
        self
    }

    /// Sends what `build` makes of a secondary click on the empty part.
    pub fn on_background_context(mut self, build: impl Fn(&PointerEvent) -> M + 'static) -> Self {
        self.on_context = Some(Rc::new(build));
        self
    }
}

impl<M> Styled for RowList<M> {
    /// How the list is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M: 'static> RowList<M> {
    /// Builds the scroll area on first use; `theme_scrollbar` is the width a
    /// scrollbar takes, kept free at the right edge while the rows scroll.
    fn build(&mut self, theme_scrollbar: f32) {
        if self.inner.is_some() {
            return;
        }
        let Some(build) = self.build.take() else {
            return;
        };
        let rows = virtual_list::<M, Box<dyn Element<M>>>(self.count, self.row_height, build);
        let reserve = if self.scroll.get().scrolls_vertically() {
            theme_scrollbar
        } else {
            0.0
        };
        let mut holder: Div<M> = v_flex::<M>().pr(reserve).child(rows);
        let behavior = holder.behavior_mut();
        behavior.focus = Some(self.id);
        if let Some(handle) = self.on_key.clone() {
            behavior.key = Some(Rc::new(move |key: &KeyEvent| match handle(key) {
                Some(message) => Response::Message(message),
                None => Response::Ignored,
            }));
        }
        if let Some(build) = self.on_background.clone() {
            behavior.click = Some(Rc::new(move |event| Some(build(&event))));
        }
        if let Some(build) = self.on_context.clone() {
            behavior.secondary_click = Some(Rc::new(move |event| Some(build(&event))));
        }
        self.inner = Some(scroll_area(self.scroll.clone(), holder));
    }
}

impl<M: 'static> Element<M> for RowList<M> {
    /// The list's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The room offered; the rows scroll.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        self.build(cx.theme.metrics.scrollbar);
        match &mut self.inner {
            Some(inner) => inner.measure(available, cx),
            None => Size::ZERO,
        }
    }

    /// Paints the rows in sight.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.build(cx.theme.metrics.scrollbar);
        if let Some(inner) = &mut self.inner {
            inner.paint(bounds, cx);
        }
    }
}

/// Scrolls just far enough to show row `index` of a list of rows.
pub fn reveal_row(scroll: &ScrollHandle, index: usize, row_height: f32) -> bool {
    let mut state = scroll.get();
    let moved = state.reveal(
        Rect::from_xywh(0.0, index as f32 * row_height, 1.0, row_height),
        0.0,
    );
    scroll.set(state);
    moved
}
