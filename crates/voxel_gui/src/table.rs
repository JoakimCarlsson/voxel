//! Tables: the two-column property table of the inspector and the general
//! table of the profiler and project panels.
//!
//! [`property_table`] lays labelled rows out the way the C++ inspector's
//! two stretch columns did: the label takes a fixed share of the width, the
//! value the rest, and a row is as tall as its tallest value. [`table`] is a
//! general table: a header that stays put while the rows scroll, columns
//! that stretch or have a fixed width and are resized by dragging the edge of
//! their header cell, sorting by header click, and rows built only when they
//! are in sight, so a table of a hundred thousand rows costs a screenful.
//! A table row is a few cells and a selected flag, and takes the handlers of
//! [`Interactive`]; a [`TreeRow`](crate::TreeRow) made a
//! [`cell`](crate::TreeRow::cell) goes in the first cell for a tree table.

use std::rc::Rc;

use crate::behavior::{Behavior, Interactive};
use crate::draw::RectStyle;
use crate::element::{Element, IntoElement, LayoutContext, PaintContext};
use crate::geometry::{Point, Rect, Size};
use crate::icons;
use crate::input::{CursorShape, FocusId, KeyEvent};
use crate::label::TextAlign;
use crate::paint_kit::{centered_y, draw_glyph, draw_text_at};
use crate::scroll::{ScrollHandle, scroll_state};
use crate::states::Shared;
use crate::style::{Length, Style, Styled};
use crate::tree::{RowList, row_list};

/// The padding at the sides of a cell.
const CELL_PAD: f32 = 6.0;
/// The width of the grab area on a header cell's right edge.
const GRAB: f32 = 6.0;
/// The space between rows of a property table.
const ROW_GAP: f32 = 2.0;
/// The space between the label and the value of a property row.
const COLUMN_GAP: f32 = 8.0;

/// What a property row holds.
enum PropertyKind<M> {
    /// A label and its value.
    Pair {
        /// The words.
        label: String,
        /// The control.
        value: Box<dyn Element<M>>,
        /// What the label's tooltip says.
        tooltip: Option<Rc<str>>,
    },
    /// An element across both columns.
    Span(Box<dyn Element<M>>),
}

/// One row of a property table.
pub struct PropertyRow<M> {
    /// What the row holds.
    kind: PropertyKind<M>,
    /// Whether the label is drawn secondary.
    muted: bool,
}

/// A row with a label and a value control.
pub fn property_row<M>(label: impl Into<String>, value: impl IntoElement<M>) -> PropertyRow<M> {
    PropertyRow {
        kind: PropertyKind::Pair {
            label: label.into(),
            value: value.into_element(),
            tooltip: None,
        },
        muted: false,
    }
}

/// A row whose element spans both columns, such as a section heading.
pub fn property_span<M>(content: impl IntoElement<M>) -> PropertyRow<M> {
    PropertyRow {
        kind: PropertyKind::Span(content.into_element()),
        muted: false,
    }
}

impl<M> PropertyRow<M> {
    /// Shows `text` when the pointer rests on the label.
    pub fn tooltip(mut self, text: impl AsRef<str>) -> Self {
        if let PropertyKind::Pair { tooltip, .. } = &mut self.kind {
            *tooltip = Some(Rc::from(text.as_ref()));
        }
        self
    }

    /// Draws the label in the secondary colour.
    pub fn muted(mut self) -> Self {
        self.muted = true;
        self
    }
}

/// Labelled rows in two columns.
pub struct PropertyTable<M> {
    /// The rows from top to bottom.
    rows: Vec<PropertyRow<M>>,
    /// The share of the width the label column takes.
    ratio: f32,
    /// How the table is sized in its parent.
    style: Style,
    /// The height of each row from the last measurement.
    heights: Vec<f32>,
}

/// A property table over `rows`.
pub fn property_table<M>(rows: impl IntoIterator<Item = PropertyRow<M>>) -> PropertyTable<M> {
    PropertyTable {
        rows: rows.into_iter().collect(),
        ratio: 0.38,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
        heights: Vec::new(),
    }
}

impl<M> PropertyTable<M> {
    /// Gives the label column `ratio` of the width.
    pub fn label_ratio(mut self, ratio: f32) -> Self {
        self.ratio = ratio.clamp(0.1, 0.9);
        self
    }

    /// The width of the label column and the left edge of the value column
    /// within a table `width` wide.
    fn columns(&self, width: f32) -> (f32, f32) {
        let label = (width * self.ratio).floor();
        (label, label + COLUMN_GAP)
    }

    /// Measures every row against a width, filling `heights`.
    fn measure_rows(&mut self, width: f32, cx: &mut LayoutContext<'_>) -> f32 {
        let (_, value_x) = self.columns(width);
        let control = cx.theme.control_height();
        let value_width = (width - value_x).max(0.0);
        self.heights.clear();
        for row in &mut self.rows {
            let height = match &mut row.kind {
                PropertyKind::Pair { value, .. } => value
                    .measure(Size::new(value_width, f32::INFINITY), cx)
                    .height
                    .max(control),
                PropertyKind::Span(content) => content
                    .measure(Size::new(width, f32::INFINITY), cx)
                    .height
                    .max(control),
            };
            self.heights.push(height);
        }
        self.heights.iter().sum::<f32>() + ROW_GAP * self.rows.len().saturating_sub(1) as f32
    }
}

impl<M> Styled for PropertyTable<M> {
    /// How the table is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Element<M> for PropertyTable<M> {
    /// The table's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// As wide as the room offered, as tall as its rows.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => 240.0,
        };
        let height = self.measure_rows(width, cx);
        Size::new(width, height)
    }

    /// Paints each row's label and places its value beside it.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.measure_rows(bounds.width(), &mut cx.layout());
        let (label_width, value_x) = self.columns(bounds.width());
        let theme = cx.theme;
        let font = theme.body();
        let value_width = (bounds.width() - value_x).max(0.0);
        let mut y = bounds.top();
        for (row, height) in self.rows.iter_mut().zip(self.heights.clone()) {
            let band = Rect::from_xywh(bounds.left(), y, bounds.width(), height);
            match &mut row.kind {
                PropertyKind::Pair {
                    label,
                    value,
                    tooltip,
                } => {
                    let label_area = Rect::from_xywh(bounds.left(), y, label_width, height);
                    cx.begin_region(
                        label_area,
                        Behavior {
                            tooltip: tooltip.clone(),
                            ..Behavior::default()
                        },
                    );
                    let color = if row.muted {
                        theme.palette.text_secondary
                    } else {
                        theme.palette.text
                    };
                    let control = theme.control_height();
                    let top_band = Rect::from_xywh(bounds.left(), y, label_width, control);
                    let fitted = cx.text.truncate(label, font, label_width - 2.0);
                    draw_text_at(cx, bounds.left() + 2.0, top_band, &fitted, font, color);
                    cx.end_region();
                    let size =
                        value.measure(Size::new(value_width, f32::INFINITY), &mut cx.layout());
                    let rect = Rect::new(
                        Point::new(bounds.left() + value_x, y),
                        Size::new(value_width, size.height),
                    );
                    value.paint(rect, cx);
                }
                PropertyKind::Span(content) => {
                    content.paint(band, cx);
                }
            }
            y += height + ROW_GAP;
        }
    }
}

/// How wide a column is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColumnWidth {
    /// A fixed number of logical pixels.
    Fixed(f32),
    /// A share of what the fixed columns leave, by weight.
    Stretch(f32),
}

/// A column of a table.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// The header's words.
    pub title: String,
    /// How wide the column is.
    pub width: ColumnWidth,
    /// The narrowest the column can be dragged or squeezed to.
    pub min_width: f32,
    /// Whether dragging the edge of the header cell resizes the column.
    pub resizable: bool,
    /// Whether a click on the header sorts by the column.
    pub sortable: bool,
    /// Where the cells' content sits horizontally.
    pub align: TextAlign,
}

impl Column {
    /// A column that stretches with `weight`.
    pub fn stretch(title: impl Into<String>, weight: f32) -> Self {
        Self {
            title: title.into(),
            width: ColumnWidth::Stretch(weight),
            min_width: 30.0,
            resizable: true,
            sortable: false,
            align: TextAlign::Start,
        }
    }

    /// A column of fixed `width`.
    pub fn fixed(title: impl Into<String>, width: f32) -> Self {
        Self {
            width: ColumnWidth::Fixed(width),
            ..Self::stretch(title, 1.0)
        }
    }

    /// The column, sorted by a click on its header.
    pub fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }

    /// The column, with its content against the right edge.
    pub fn right_aligned(mut self) -> Self {
        self.align = TextAlign::End;
        self
    }

    /// The column, whose width is not changed by dragging.
    pub fn fixed_size(mut self) -> Self {
        self.resizable = false;
        self
    }
}

/// The widths of columns in a table `available` wide.
///
/// A column with an override takes it; the rest take their fixed width or a
/// share of what is left by weight, never less than their minimum.
pub fn resolve_widths(columns: &[Column], overrides: &[Option<f32>], available: f32) -> Vec<f32> {
    let fixed = |index: usize| -> Option<f32> {
        overrides
            .get(index)
            .copied()
            .flatten()
            .or(match columns[index].width {
                ColumnWidth::Fixed(width) => Some(width),
                ColumnWidth::Stretch(_) => None,
            })
    };
    let used: f32 = (0..columns.len()).filter_map(fixed).sum();
    let weight: f32 = columns
        .iter()
        .enumerate()
        .filter(|(index, _)| fixed(*index).is_none())
        .map(|(_, column)| match column.width {
            ColumnWidth::Stretch(weight) => weight.max(0.0),
            ColumnWidth::Fixed(_) => 0.0,
        })
        .sum();
    let leftover = (available - used).max(0.0);
    (0..columns.len())
        .map(|index| {
            let width = match (fixed(index), columns[index].width) {
                (Some(width), _) => width,
                (None, ColumnWidth::Stretch(own)) if weight > 0.0 => {
                    leftover * own.max(0.0) / weight
                }
                _ => 0.0,
            };
            width.max(columns[index].min_width)
        })
        .collect()
}

/// What a table keeps between frames.
pub struct TableState {
    /// The widths columns were dragged to.
    overrides: Vec<Option<f32>>,
    /// The widths the columns had when last painted.
    widths: Vec<f32>,
    /// How far the rows are scrolled.
    scroll: ScrollHandle,
}

impl Default for TableState {
    /// A table scrolled to the top with its columns at their natural widths.
    fn default() -> Self {
        Self {
            overrides: Vec::new(),
            widths: Vec::new(),
            scroll: scroll_state(),
        }
    }
}

impl TableState {
    /// The widths the columns had when last painted.
    pub fn widths(&self) -> &[f32] {
        &self.widths
    }

    /// The scroll state of the rows.
    pub fn scroll(&self) -> ScrollHandle {
        self.scroll.clone()
    }

    /// Puts the columns back at their natural widths.
    pub fn reset_widths(&mut self) {
        self.overrides.clear();
    }

    /// Fixes the width of a column, as dragging its header edge does.
    pub fn set_width(&mut self, column: usize, width: f32) {
        if self.overrides.len() <= column {
            self.overrides.resize(column + 1, None);
        }
        self.overrides[column] = Some(width);
    }
}

/// The state of one table, shared with the caller.
pub type TableHandle = Shared<TableState>;

/// A fresh table state.
pub fn table_state() -> TableHandle {
    TableHandle::default()
}

/// One row of a table.
pub struct TableRow<M> {
    /// The cells from the first column.
    cells: Vec<Box<dyn Element<M>>>,
    /// Whether the row is selected.
    selected: bool,
    /// What the row does with input.
    behavior: Behavior<M>,
}

/// A row of `cells`, one per column.
pub fn table_row<M>(cells: impl IntoIterator<Item = Box<dyn Element<M>>>) -> TableRow<M> {
    TableRow {
        cells: cells.into_iter().collect(),
        selected: false,
        behavior: Behavior::default(),
    }
}

impl<M> TableRow<M> {
    /// Draws the row selected.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
}

impl<M> Interactive<M> for TableRow<M> {
    /// What the row does with input.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

/// Where the columns of a table sit.
struct ColumnLayout {
    /// The left edge of each column relative to the table.
    lefts: Vec<f32>,
    /// The width of each column.
    widths: Vec<f32>,
    /// Where each column's content sits.
    aligns: Vec<TextAlign>,
}

/// A table row placed in its columns.
struct PlacedRow<M> {
    /// The row.
    row: Option<TableRow<M>>,
    /// The columns.
    layout: Rc<ColumnLayout>,
    /// Whether the row is an odd one, for striping.
    odd: bool,
    /// Whether odd rows are tinted.
    striped: bool,
}

impl<M> Element<M> for PlacedRow<M> {
    /// The room offered.
    fn measure(&mut self, available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        available
    }

    /// Paints the row's fill and its cells.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let Some(mut row) = self.row.take() else {
            return;
        };
        let theme = cx.theme;
        let palette = theme.palette;
        row.behavior.cursor.get_or_insert(CursorShape::Arrow);
        let interaction = cx.begin_region(bounds, std::mem::take(&mut row.behavior));
        if self.striped && self.odd {
            cx.fill_rect(bounds, palette.title_bar.alpha(0.35));
        }
        if row.selected {
            cx.fill_rect(bounds, theme.selection);
        }
        if interaction.hovered || interaction.pressed {
            cx.fill_rect(
                bounds,
                palette
                    .input_hovered
                    .alpha(if row.selected { 0.4 } else { 0.7 }),
            );
        }
        if interaction.drop_hovered {
            cx.stroke_rect(bounds, theme.accent, 1.0, 0.0);
        }
        for (index, cell) in row.cells.iter_mut().enumerate() {
            let (Some(left), Some(width)) =
                (self.layout.lefts.get(index), self.layout.widths.get(index))
            else {
                break;
            };
            let area = Rect::from_xywh(
                bounds.left() + left + CELL_PAD,
                bounds.top(),
                (width - CELL_PAD * 2.0).max(0.0),
                bounds.height(),
            );
            let size = cell.measure(Size::new(area.width(), area.height()), &mut cx.layout());
            let x = match self.layout.aligns[index] {
                TextAlign::Start => area.left(),
                TextAlign::Center => area.left() + ((area.width() - size.width) * 0.5).floor(),
                TextAlign::End => area.right() - size.width.min(area.width()),
            };
            let placed = Rect::new(
                Point::new(x, centered_y(bounds, size.height.min(bounds.height()))),
                Size::new(
                    size.width.min(area.width()),
                    size.height.min(bounds.height()),
                ),
            );
            cx.with_clip(area, |cx| cell.paint(placed, cx));
        }
        cx.end_region();
    }
}

/// What builds a table row.
type BuildTableRow<M> = Box<dyn FnMut(usize) -> TableRow<M>>;
/// What handles a key in the rows.
type OnKey<M> = Rc<dyn Fn(&KeyEvent) -> Option<M>>;
/// What a click on a header sends, given the column.
type OnColumn<M> = Rc<dyn Fn(usize) -> M>;

/// A table with a header that stays put and rows built on demand.
pub struct Table<M> {
    /// The name of the rows' list for keyboard focus.
    id: FocusId,
    /// The state kept between frames.
    state: TableHandle,
    /// The columns.
    columns: Vec<Column>,
    /// How many rows there are.
    count: usize,
    /// The height of a row.
    row_height: f32,
    /// Builds a row; taken when the table paints.
    build: Option<BuildTableRow<M>>,
    /// The column sorted by and whether ascending.
    sorted: Option<(usize, bool)>,
    /// What a header click on a sortable column sends.
    on_sort: Option<OnColumn<M>>,
    /// What keys send while the rows have focus.
    on_key: Option<OnKey<M>>,
    /// Whether odd rows are tinted.
    striped: bool,
    /// How the table is sized in its parent.
    style: Style,
}

/// A table of `count` rows built by `build`, in `columns`.
pub fn table<M>(
    id: FocusId,
    state: TableHandle,
    columns: Vec<Column>,
    count: usize,
    row_height: f32,
    build: impl FnMut(usize) -> TableRow<M> + 'static,
) -> Table<M> {
    Table {
        id,
        state,
        columns,
        count,
        row_height,
        build: Some(Box::new(build)),
        sorted: None,
        on_sort: None,
        on_key: None,
        striped: false,
        style: Style {
            width: Length::Full,
            height: Length::Full,
            ..Style::default()
        },
    }
}

impl<M> Table<M> {
    /// Marks a column as the one sorted by.
    pub fn sorted(mut self, column: usize, ascending: bool) -> Self {
        self.sorted = Some((column, ascending));
        self
    }

    /// Sends what `build` makes of the column whose header was clicked.
    pub fn on_sort(mut self, build: impl Fn(usize) -> M + 'static) -> Self {
        self.on_sort = Some(Rc::new(build));
        self
    }

    /// Offers keys to `handle` while the rows have keyboard focus.
    pub fn on_key(mut self, handle: impl Fn(&KeyEvent) -> Option<M> + 'static) -> Self {
        self.on_key = Some(Rc::new(handle));
        self
    }

    /// Tints every other row.
    pub fn striped(mut self) -> Self {
        self.striped = true;
        self
    }
}

impl<M> Styled for Table<M> {
    /// How the table is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M: 'static> Table<M> {
    /// Paints the header: titles, sort marks, sort clicks and resize grabs.
    fn paint_header(&self, header: Rect, layout: &ColumnLayout, cx: &mut PaintContext<'_, M>) {
        let theme = cx.theme;
        let palette = theme.palette;
        let font = theme.body();
        cx.fill_rect(header, palette.title_bar);
        cx.fill_rect(
            Rect::from_xywh(header.left(), header.bottom() - 1.0, header.width(), 1.0),
            palette.border,
        );
        for (index, column) in self.columns.iter().enumerate() {
            let cell = Rect::from_xywh(
                header.left() + layout.lefts[index],
                header.top(),
                layout.widths[index],
                header.height(),
            );
            let sortable = column.sortable && self.on_sort.is_some();
            let click = self.on_sort.clone().filter(|_| sortable).map(|build| {
                Rc::new(move |_| Some(build(index)))
                    as crate::behavior::Handler<crate::input::PointerEvent, M>
            });
            let interaction = cx.region(
                cell,
                Behavior {
                    click,
                    cursor: Some(CursorShape::Arrow),
                    ..Behavior::default()
                },
            );
            if interaction.hovered && sortable {
                cx.fill_rect(cell, palette.input_hovered);
            }
            let mut right = cell.right() - CELL_PAD;
            if let Some((sorted, ascending)) = self.sorted
                && sorted == index
            {
                let slot = Rect::from_xywh(right - 12.0, cell.top(), 12.0, cell.height());
                let glyph = if ascending {
                    icons::ARROW_UP
                } else {
                    icons::ARROW_DOWN
                };
                draw_glyph(cx, slot, glyph, 11.0, palette.text_secondary);
                right -= 14.0;
            }
            let title = cx.text.truncate(
                &column.title,
                font,
                (right - cell.left() - CELL_PAD).max(0.0),
            );
            let width = cx.measure_text(&title, font).width;
            let x = match column.align {
                TextAlign::End => (right - width).max(cell.left() + CELL_PAD),
                TextAlign::Center => cell.left() + ((cell.width() - width) * 0.5).floor(),
                TextAlign::Start => cell.left() + CELL_PAD,
            };
            draw_text_at(cx, x, cell, &title, font, palette.text_secondary);
        }
        for (index, column) in self.columns.iter().enumerate() {
            if !column.resizable {
                continue;
            }
            let cell = Rect::from_xywh(
                header.left() + layout.lefts[index],
                header.top(),
                layout.widths[index],
                header.height(),
            );
            self.paint_grab(cell, index, cx);
        }
    }

    /// Registers the grab on the right edge of a header cell and draws the
    /// divider.
    fn paint_grab(&self, cell: Rect, index: usize, cx: &mut PaintContext<'_, M>) {
        let palette = cx.theme.palette;
        let grab = Rect::from_xywh(cell.right() - GRAB * 0.5, cell.top(), GRAB, cell.height());
        let start = cell.width();
        let minimum = self.columns[index].min_width;
        let state = self.state.clone();
        let drag = move |event: crate::input::DragEvent| {
            let width = (start + event.position.x - event.start.x).max(minimum);
            state.borrow_mut().set_width(index, width.round());
            None
        };
        let interaction = cx.region(
            grab,
            Behavior {
                drag: Some(Rc::new(drag)),
                drag_threshold: Some(0.0),
                cursor: Some(CursorShape::ResizeHorizontal),
                opaque: true,
                ..Behavior::default()
            },
        );
        let color = if interaction.hovered || interaction.pressed {
            cx.theme.accent
        } else {
            palette.border
        };
        cx.fill_rect(
            Rect::from_xywh(
                cell.right() - 1.0,
                cell.top() + 4.0,
                1.0,
                cell.height() - 8.0,
            ),
            color,
        );
    }
}

impl<M: 'static> Element<M> for Table<M> {
    /// The table's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The room offered, or the header and every row when it is unbounded.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => 400.0,
        };
        let natural = cx.theme.control_height() + self.count as f32 * self.row_height;
        let height = match self.style.height {
            Length::Px(pixels) => pixels,
            _ if available.height.is_finite() => available.height,
            _ => natural,
        };
        Size::new(width, height)
    }

    /// Paints the header, then the rows under it.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let header_height = cx.theme.control_height();
        let rows_height = self.count as f32 * self.row_height;
        let scrolls = rows_height > bounds.height() - header_height + 0.5;
        let reserve = if scrolls {
            cx.theme.metrics.scrollbar
        } else {
            0.0
        };
        let widths = {
            let state = self.state.borrow();
            resolve_widths(&self.columns, &state.overrides, bounds.width() - reserve)
        };
        self.state.borrow_mut().widths = widths.clone();
        let mut lefts = Vec::with_capacity(widths.len());
        let mut left = 0.0;
        for width in &widths {
            lefts.push(left);
            left += width;
        }
        let layout = Rc::new(ColumnLayout {
            lefts,
            widths,
            aligns: self.columns.iter().map(|column| column.align).collect(),
        });
        let header = Rect::from_xywh(bounds.left(), bounds.top(), bounds.width(), header_height);
        cx.with_clip(header, |cx| self.paint_header(header, &layout, cx));
        let Some(mut build) = self.build.take() else {
            return;
        };
        let striped = self.striped;
        let rows_layout = layout.clone();
        let mut list: RowList<M> = row_list(
            self.id,
            self.state.borrow().scroll.clone(),
            self.count,
            self.row_height,
            move |index| PlacedRow {
                row: Some(build(index)),
                layout: rows_layout.clone(),
                odd: index % 2 == 1,
                striped,
            },
        );
        if let Some(handle) = self.on_key.clone() {
            list = list.on_key(move |key| handle(key));
        }
        let body = Rect::from_xywh(
            bounds.left(),
            header.bottom(),
            bounds.width(),
            (bounds.height() - header_height).max(0.0),
        );
        cx.rect(body, &RectStyle::filled(cx.theme.palette.panel_background));
        list.paint(body, cx);
    }
}
