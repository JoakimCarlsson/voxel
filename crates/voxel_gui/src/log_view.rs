//! The log view: lines of text that can be selected like a document, the
//! replacement of the console panel's hand-made output child.
//!
//! The view draws only the lines in sight, so a log of a hundred thousand
//! lines costs a screenful. Dragging selects by character across lines,
//! double click selects a word, Ctrl+A selects everything and Ctrl+C copies
//! the selection (the whole log when nothing is selected) to the clipboard.
//! While the view is scrolled to the bottom it stays there as lines arrive,
//! and scrolling up stops it following until the bottom is reached again.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::behavior::Behavior;
use crate::color::Rgba;
use crate::edit::TextEdit;
use crate::element::{Element, LayoutContext, PaintContext};
use crate::geometry::{Point, Rect, Size};
use crate::input::{
    Clipboard, CursorShape, DragEvent, DragPhase, FocusId, KeyEvent, ModifiersExt, PhysicalKey,
    PointerEvent, Response,
};
use crate::scroll::{ScrollHandle, ScrollState, scroll_area, scroll_state};
use crate::states::Shared;
use crate::style::{Length, Style, Styled};
use crate::text::ShapedRun;

/// A position in a log: a line and a byte offset in it.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct TextPoint {
    /// The line, from zero.
    pub row: usize,
    /// The byte offset in the line, on a character boundary.
    pub column: usize,
}

/// One line of a log.
#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    /// The words.
    pub text: String,
    /// The colour; the theme's text colour when unset.
    pub color: Option<Rgba>,
}

impl LogLine {
    /// A line in the theme's text colour.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            color: None,
        }
    }

    /// The line in a colour.
    pub fn colored(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }
}

/// What a log view keeps between frames.
pub struct LogViewState {
    /// Where the selection started.
    anchor: Option<TextPoint>,
    /// Where the selection ends now.
    head: Option<TextPoint>,
    /// Whether the pointer is selecting.
    dragging: bool,
    /// How far the lines are scrolled.
    scroll: ScrollHandle,
}

impl Default for LogViewState {
    /// A log scrolled to the top with nothing selected.
    fn default() -> Self {
        Self {
            anchor: None,
            head: None,
            dragging: false,
            scroll: scroll_state(),
        }
    }
}

impl LogViewState {
    /// The selected span, earlier end first; none when it is empty.
    pub fn selection(&self) -> Option<(TextPoint, TextPoint)> {
        let (anchor, head) = (self.anchor?, self.head?);
        if anchor == head {
            return None;
        }
        Some((anchor.min(head), anchor.max(head)))
    }

    /// Selects from one position to another.
    pub fn select(&mut self, anchor: TextPoint, head: TextPoint) {
        self.anchor = Some(anchor);
        self.head = Some(head);
        self.dragging = false;
    }

    /// Clears the selection.
    pub fn clear_selection(&mut self) {
        self.anchor = None;
        self.head = None;
        self.dragging = false;
    }

    /// Selects every line of a log of `count` lines, the last of `last_len`
    /// bytes.
    pub fn select_all(&mut self, count: usize, last_len: usize) {
        if count == 0 {
            self.clear_selection();
            return;
        }
        self.anchor = Some(TextPoint { row: 0, column: 0 });
        self.head = Some(TextPoint {
            row: count - 1,
            column: last_len,
        });
    }

    /// The selected text with lines joined by newlines, or the whole log when
    /// nothing is selected.
    pub fn copy_text(&self, count: usize, line: &dyn Fn(usize) -> String) -> String {
        match self.selection() {
            Some((first, last)) => selected_text(first, last, count, line),
            None => selected_text(
                TextPoint { row: 0, column: 0 },
                TextPoint {
                    row: count,
                    column: 0,
                },
                count,
                line,
            ),
        }
    }

    /// The scroll state of the lines.
    pub fn scroll(&self) -> ScrollHandle {
        self.scroll.clone()
    }
}

/// The text from `first` to `last`, lines joined by newlines; a `last` row
/// past the end takes whole lines, each ended by a newline.
fn selected_text(
    first: TextPoint,
    last: TextPoint,
    count: usize,
    line: &dyn Fn(usize) -> String,
) -> String {
    let mut text = String::new();
    let whole = last.row >= count;
    let end_row = if whole { count } else { last.row + 1 };
    for row in first.row..end_row {
        let content = line(row);
        let from = if row == first.row {
            first.column.min(content.len())
        } else {
            0
        };
        let to = if !whole && row == last.row {
            last.column.min(content.len())
        } else {
            content.len()
        };
        if to > from {
            text.push_str(&content[from..to]);
        }
        if whole || row != last.row {
            text.push('\n');
        }
    }
    text
}

/// The state of one log view, shared with the caller.
pub type LogHandle = Shared<LogViewState>;

/// A fresh log view state.
pub fn log_state() -> LogHandle {
    LogHandle::default()
}

/// What supplies a line of the log.
type LineSource = Rc<dyn Fn(usize) -> LogLine>;

/// The lines in sight, shaped, for mapping the pointer to the text.
struct LineMap {
    /// The shaped run of each row in sight.
    runs: HashMap<usize, Arc<ShapedRun>>,
    /// The first and one past the last row in sight.
    visible: (usize, usize),
    /// How many lines there are.
    count: usize,
    /// The top of the first line in the window.
    top: f32,
    /// The left edge of the text.
    left: f32,
    /// The height of a line.
    row_height: f32,
    /// The text of the lines, for rows out of sight.
    line: LineSource,
}

impl LineMap {
    /// The position in the text nearest a point.
    fn point_at(&self, at: Point) -> TextPoint {
        if self.count == 0 {
            return TextPoint::default();
        }
        let row = ((at.y - self.top) / self.row_height).floor();
        let row = (row.max(0.0) as usize).min(self.count - 1);
        let column = match self.runs.get(&row) {
            Some(run) => run.byte_at_x(at.x - self.left),
            None if row < self.visible.0 => 0,
            None => (self.line)(row).text.len(),
        };
        TextPoint { row, column }
    }
}

/// A scrolling, selectable log.
pub struct LogView {
    /// The name of the view for keyboard focus.
    id: FocusId,
    /// The state kept between frames.
    state: LogHandle,
    /// How many lines there are.
    count: usize,
    /// Supplies a line.
    line: LineSource,
    /// Whether the view stays at the bottom as lines arrive.
    follow: bool,
    /// How the view is sized in its parent.
    style: Style,
}

/// A log of `count` lines supplied by `line`.
pub fn log_view(
    id: FocusId,
    state: LogHandle,
    count: usize,
    line: impl Fn(usize) -> LogLine + 'static,
) -> LogView {
    LogView {
        id,
        state,
        count,
        line: Rc::new(line),
        follow: true,
        style: Style {
            width: Length::Full,
            height: Length::Full,
            ..Style::default()
        },
    }
}

impl LogView {
    /// Whether the view follows new lines while at the bottom; on by default.
    pub fn follow(mut self, follow: bool) -> Self {
        self.follow = follow;
        self
    }
}

impl Styled for LogView {
    /// How the view is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// What the keyboard does in a log.
struct LogKeys {
    /// The state.
    state: LogHandle,
    /// How many lines there are.
    count: usize,
    /// Supplies a line.
    line: LineSource,
    /// The clipboard.
    clipboard: Clipboard,
}

impl LogKeys {
    /// Applies a key: Ctrl+A selects everything and Ctrl+C copies.
    fn handle<M>(&self, key: &KeyEvent) -> Response<M> {
        if !key.pressed || !key.modifiers.command() {
            return Response::Ignored;
        }
        match key.key {
            PhysicalKey::A => {
                let last_len = self
                    .count
                    .checked_sub(1)
                    .map_or(0, |row| (self.line)(row).text.len());
                self.state.borrow_mut().select_all(self.count, last_len);
                Response::Consumed
            }
            PhysicalKey::C => {
                let line = Rc::clone(&self.line);
                let text = self
                    .state
                    .borrow()
                    .copy_text(self.count, &move |row| line(row).text);
                self.clipboard.set_text(&text);
                Response::Consumed
            }
            _ => Response::Ignored,
        }
    }
}

/// The lines themselves, painted inside the scroll area.
struct LogContent {
    /// The name of the view.
    id: FocusId,
    /// The state.
    state: LogHandle,
    /// How many lines there are.
    count: usize,
    /// Supplies a line.
    line: LineSource,
}

/// The height of a line of the log in a theme.
fn row_height_of(theme: &crate::theme::Theme) -> f32 {
    theme.line_height(theme.type_scale.body)
}

impl<M: 'static> Element<M> for LogContent {
    /// As tall as every line, as wide as the room offered.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let width = if available.width.is_finite() {
            available.width
        } else {
            0.0
        };
        Size::new(width, self.count as f32 * row_height_of(cx.theme))
    }

    /// Shapes and paints the lines in sight with the selection under them.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let theme = cx.theme;
        let font = theme.body();
        let row_height = row_height_of(theme);
        let clip = cx.clip();
        let rows = crate::virtual_list::visible_rows(
            clip.top() - bounds.top(),
            clip.bottom() - bounds.top(),
            row_height,
            self.count,
            0,
        );
        let left = bounds.left() + 6.0;
        let mut runs = HashMap::new();
        let mut lines = Vec::new();
        for row in rows.clone() {
            let line = (self.line)(row);
            runs.insert(row, cx.shape(&line.text, font));
            lines.push(line);
        }
        let map = Rc::new(LineMap {
            runs,
            visible: (rows.start, rows.end),
            count: self.count,
            top: bounds.top(),
            left,
            row_height,
            line: self.line.clone(),
        });
        let state = self.state.clone();
        let scroll = state.borrow().scroll.clone();
        let drag_map = map.clone();
        let drag_state = state.clone();
        let drag = move |event: DragEvent| {
            let mut state = drag_state.borrow_mut();
            match event.phase {
                DragPhase::Start => {
                    let point = drag_map.point_at(event.position);
                    state.anchor = Some(point);
                    state.head = Some(point);
                    state.dragging = true;
                }
                DragPhase::Move if state.dragging => {
                    let view = scroll.get();
                    let top = view_top(&view, &drag_map);
                    let bottom = top + view.viewport.height;
                    let mut moved = view;
                    if event.position.y < top {
                        moved.scroll_by(0.0, event.position.y - top);
                    } else if event.position.y > bottom {
                        moved.scroll_by(0.0, event.position.y - bottom);
                    }
                    scroll.set(moved);
                    state.head = Some(drag_map.point_at(event.position));
                }
                DragPhase::Move => {}
                DragPhase::End | DragPhase::Cancel => state.dragging = false,
            }
            None
        };
        let word_map = map.clone();
        let word_state = state.clone();
        let word = move |event: PointerEvent| {
            let point = word_map.point_at(event.position);
            let text = (word_map.line)(point.row).text;
            let mut edit = TextEdit::single_line(text);
            edit.select_word_at(point.column);
            if let Some(range) = edit.selection() {
                let mut state = word_state.borrow_mut();
                state.anchor = Some(TextPoint {
                    row: point.row,
                    column: range.start,
                });
                state.head = Some(TextPoint {
                    row: point.row,
                    column: range.end,
                });
            }
            None
        };
        let keys = Rc::new(LogKeys {
            state: state.clone(),
            count: self.count,
            line: self.line.clone(),
            clipboard: cx.clipboard().clone(),
        });
        cx.begin_region(
            bounds,
            Behavior {
                drag: Some(Rc::new(drag)),
                drag_threshold: Some(0.0),
                double_click: Some(Rc::new(word)),
                key: Some(Rc::new(move |key: &KeyEvent| keys.handle(key))),
                focus: Some(self.id),
                cursor: Some(CursorShape::TextInput),
                ..Behavior::default()
            },
        );
        let selection = self.state.borrow().selection();
        let palette = theme.palette;
        for (offset, row) in rows.enumerate() {
            let line = &lines[offset];
            let run = &map.runs[&row];
            let y = bounds.top() + row as f32 * row_height;
            if let Some((first, last)) = selection
                && row >= first.row
                && row <= last.row
            {
                let length = line.text.len();
                let from = if row == first.row {
                    first.column.min(length)
                } else {
                    0
                };
                let to = if row == last.row {
                    last.column.min(length)
                } else {
                    length
                };
                let x0 = left + run.caret_x_at_byte(from);
                let mut x1 = left + run.caret_x_at_byte(to);
                if row < last.row {
                    x1 += 4.0;
                }
                if x1 > x0 {
                    cx.fill_rect(Rect::from_xywh(x0, y, x1 - x0, row_height), theme.selection);
                }
            }
            let color = line.color.unwrap_or(palette.text);
            cx.draw_run(Point::new(left, y), run, color);
        }
        cx.end_region();
    }
}

/// The top of the window of a scrolled view, in window coordinates.
fn view_top(view: &ScrollState, map: &LineMap) -> f32 {
    map.top + view.offset.y
}

impl<M: 'static> Element<M> for LogView {
    /// The view's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The room offered; the lines scroll.
    fn measure(&mut self, available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        let pick = |length: Length, room: f32| match length {
            Length::Px(pixels) => pixels,
            _ if room.is_finite() => room,
            _ => 0.0,
        };
        Size::new(
            pick(self.style.width, available.width),
            pick(self.style.height, available.height),
        )
    }

    /// Pins the view to the bottom when it was there, then paints the lines.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let scroll = self.state.borrow().scroll.clone();
        let row_height = row_height_of(cx.theme);
        if self.follow {
            let mut view = scroll.get();
            let at_bottom = view.offset.y >= view.max_offset().y - row_height;
            if at_bottom {
                view.offset.y = f32::MAX;
                scroll.set(view);
            }
        }
        let content = LogContent {
            id: self.id,
            state: self.state.clone(),
            count: self.count,
            line: self.line.clone(),
        };
        let mut area = scroll_area::<M>(scroll, content);
        area.paint(bounds, cx);
    }
}
