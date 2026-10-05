//! The text field: a framed [`TextEdit`] with a caret, a selection, scrolling,
//! mouse placement, double click to select a word and the clipboard.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use crate::behavior::Behavior;
use crate::draw::RectStyle;
use crate::edit::{EditOutcome, TextEdit};
use crate::element::{Element, LayoutContext, PaintContext};
use crate::geometry::{Point, Rect, Size};
use crate::input::{
    CursorShape, DragEvent, DragPhase, FocusId, KeyEvent, ModifiersExt, PhysicalKey, PointerEvent,
    Response,
};
use crate::style::{Length, Style, Styled};
use crate::text::ShapedRun;

/// How long the caret stays in each state of its blink.
const BLINK: Duration = Duration::from_millis(530);

/// What a field keeps between frames: the text being edited and the scroll.
#[derive(Clone, Debug)]
pub struct FieldState {
    /// The text, caret, selection and history.
    pub edit: TextEdit,
    /// How far the text is scrolled left and up.
    pub scroll: Point,
    /// Whether the text changed since it was last committed.
    pub modified: bool,
    /// Whether the caret blink restarts at the next frame.
    touched: bool,
    /// When the caret blink started.
    blink_origin: Duration,
}

/// The state of one field, shared between the caller and the field.
pub type FieldHandle = Rc<RefCell<FieldState>>;

/// A fresh state holding text, for one line or many.
pub fn field_state(text: impl Into<String>, multiline: bool) -> FieldHandle {
    Rc::new(RefCell::new(FieldState {
        edit: TextEdit::new(text, multiline),
        scroll: Point::ZERO,
        modified: false,
        touched: true,
        blink_origin: Duration::ZERO,
    }))
}

/// A callback given the text.
type TextCallback<M> = Rc<dyn Fn(&str) -> M>;

/// A framed, editable text.
pub struct Field<M> {
    /// The name that makes the field focusable.
    id: FocusId,
    /// The text and caret, shared with the caller.
    state: FieldHandle,
    /// What is shown while the field is empty.
    placeholder: Option<String>,
    /// What a change of the text sends.
    on_change: Option<TextCallback<M>>,
    /// What Enter, or losing focus after a change, sends.
    on_commit: Option<TextCallback<M>>,
    /// What Escape sends.
    on_cancel: Option<Rc<dyn Fn() -> M>>,
    /// Whether typing is refused.
    read_only: bool,
    /// Whether the first click that focuses the field selects everything.
    select_all_on_focus: bool,
    /// Whether the field takes focus when it first appears.
    autofocus: bool,
    /// The lines of text the field is at least tall enough for.
    rows: usize,
    /// How the field is sized in its parent.
    style: Style,
}

/// A field editing `state`, focusable under `id`.
pub fn field<M>(id: FocusId, state: FieldHandle) -> Field<M> {
    Field {
        id,
        state,
        placeholder: None,
        on_change: None,
        on_commit: None,
        on_cancel: None,
        read_only: false,
        select_all_on_focus: false,
        autofocus: false,
        rows: 1,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
    }
}

impl<M> Field<M> {
    /// Shows `text` in the secondary colour while the field is empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// Sends what `build` makes of the text after every change.
    pub fn on_change(mut self, build: impl Fn(&str) -> M + 'static) -> Self {
        self.on_change = Some(Rc::new(build));
        self
    }

    /// Sends what `build` makes of the text on Enter (Ctrl+Enter in a
    /// multi-line field), and when focus is lost after a change.
    pub fn on_commit(mut self, build: impl Fn(&str) -> M + 'static) -> Self {
        self.on_commit = Some(Rc::new(build));
        self
    }

    /// Sends what `build` makes when Escape is pressed.
    pub fn on_cancel(mut self, build: impl Fn() -> M + 'static) -> Self {
        self.on_cancel = Some(Rc::new(build));
        self
    }

    /// Refuses typing; the text can still be selected and copied.
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// Selects everything when a click focuses the field.
    pub fn select_all_on_focus(mut self) -> Self {
        self.select_all_on_focus = true;
        self
    }

    /// Takes focus the first frame the field appears.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    /// Makes the field at least `rows` lines tall.
    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }
}

impl<M> Styled for Field<M> {
    /// How the field is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// The laid-out lines of a field, for mapping the pointer to the text.
struct LineMap {
    /// The byte start of each line and its shaped run.
    lines: Vec<(usize, Arc<ShapedRun>)>,
    /// The top left of the text area.
    origin: Point,
    /// How far the text is scrolled.
    scroll: Point,
    /// The height of a line.
    line_height: f32,
}

impl LineMap {
    /// The byte offset nearest a point of the window.
    fn byte_at(&self, point: Point) -> usize {
        let row = ((point.y - self.origin.y + self.scroll.y) / self.line_height).floor();
        let row = (row.max(0.0) as usize).min(self.lines.len().saturating_sub(1));
        let (start, run) = &self.lines[row];
        start + run.byte_at_x(point.x - self.origin.x + self.scroll.x)
    }
}

/// What a key does to a field.
struct KeyContext<M> {
    /// The state.
    state: FieldHandle,
    /// The clipboard.
    clipboard: crate::input::Clipboard,
    /// Change callback.
    on_change: Option<TextCallback<M>>,
    /// Commit callback.
    on_commit: Option<TextCallback<M>>,
    /// Cancel callback.
    on_cancel: Option<Rc<dyn Fn() -> M>>,
    /// Whether typing is refused.
    read_only: bool,
}

impl<M> KeyContext<M> {
    /// Applies a key to the field.
    fn handle(&self, key: &KeyEvent) -> Response<M> {
        if !key.pressed {
            return Response::Ignored;
        }
        let multiline = self.state.borrow().edit.is_multiline();
        let enter = matches!(key.key, PhysicalKey::Enter | PhysicalKey::KeypadEnter);
        if enter && (!multiline || key.modifiers.command()) {
            return self.commit();
        }
        if key.key == PhysicalKey::Escape {
            return match &self.on_cancel {
                Some(cancel) => Response::Message(cancel()),
                None => Response::Ignored,
            };
        }
        if self.read_only && !allowed_read_only(key) {
            return Response::Ignored;
        }
        let mut state = self.state.borrow_mut();
        let outcome = state.edit.handle_key(key, &self.clipboard);
        state.touched = true;
        match outcome {
            EditOutcome::Ignored => Response::Ignored,
            EditOutcome::Handled => Response::Consumed,
            EditOutcome::Changed => {
                state.modified = true;
                let text = state.edit.text().to_owned();
                drop(state);
                self.changed(&text)
            }
        }
    }

    /// Reports a change.
    fn changed(&self, text: &str) -> Response<M> {
        match &self.on_change {
            Some(change) => Response::Message(change(text)),
            None => Response::Consumed,
        }
    }

    /// Reports a commit.
    fn commit(&self) -> Response<M> {
        let text = {
            let mut state = self.state.borrow_mut();
            state.modified = false;
            state.edit.text().to_owned()
        };
        match &self.on_commit {
            Some(commit) => Response::Message(commit(&text)),
            None => Response::Consumed,
        }
    }

    /// Applies typed text.
    fn typed(&self, text: &str) -> Response<M> {
        if self.read_only {
            return Response::Ignored;
        }
        let changed = {
            let mut state = self.state.borrow_mut();
            let outcome = state.edit.insert(text);
            state.touched = true;
            state.modified = true;
            (outcome == EditOutcome::Changed).then(|| state.edit.text().to_owned())
        };
        match changed {
            Some(text) => self.changed(&text),
            None => Response::Consumed,
        }
    }
}

/// Whether a key may be used on a read-only field: movement, select all, copy.
fn allowed_read_only(key: &KeyEvent) -> bool {
    match key.key {
        PhysicalKey::Left
        | PhysicalKey::Right
        | PhysicalKey::Up
        | PhysicalKey::Down
        | PhysicalKey::Home
        | PhysicalKey::End => true,
        PhysicalKey::A | PhysicalKey::C => key.modifiers.command(),
        _ => false,
    }
}

impl<M: 'static> Element<M> for Field<M> {
    /// The field's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The room offered across, and a frame around the lines of text.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let line = cx.theme.body().line_height;
        let lines = if self.state.borrow().edit.is_multiline() {
            self.state.borrow().edit.lines().len().max(self.rows)
        } else {
            1
        };
        let pad = cx.theme.metrics.frame_padding;
        let height = lines as f32 * line + pad.vertical();
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => 160.0,
        };
        Size::new(width, height)
    }

    /// Paints the frame, selection, text and caret, and registers the region.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let theme = cx.theme;
        let font = theme.body();
        let palette = theme.palette;
        let pad = theme.metrics.frame_padding;
        let inner = bounds.inset_by(pad);
        let now = cx.now();
        let focused = cx.is_focused(self.id);

        let (ranges, text, caret, selection, multiline) = {
            let state = self.state.borrow();
            (
                state.edit.lines(),
                state.edit.text().to_owned(),
                state.edit.caret(),
                state.edit.selection(),
                state.edit.is_multiline(),
            )
        };
        let runs: Vec<(usize, Arc<ShapedRun>)> = ranges
            .iter()
            .map(|range| (range.start, cx.shape(&text[range.clone()], font)))
            .collect();
        let caret_line = ranges
            .iter()
            .position(|range| caret <= range.end)
            .unwrap_or(ranges.len().saturating_sub(1));
        let caret_x = runs
            .get(caret_line)
            .map_or(0.0, |(start, run)| run.caret_x_at_byte(caret - start));

        let scroll = {
            let mut state = self.state.borrow_mut();
            if state.touched {
                state.blink_origin = now;
                state.touched = false;
            }
            let mut scroll = state.scroll;
            let widest = runs.iter().map(|(_, run)| run.width).fold(0.0, f32::max);
            let room = inner.width();
            if caret_x - scroll.x > room - 1.0 {
                scroll.x = caret_x - room + 1.0;
            }
            if caret_x < scroll.x {
                scroll.x = caret_x;
            }
            scroll.x = scroll.x.clamp(0.0, (widest + 1.0 - room).max(0.0));
            if multiline {
                let top = caret_line as f32 * font.line_height;
                if top < scroll.y {
                    scroll.y = top;
                }
                if top + font.line_height > scroll.y + inner.height() {
                    scroll.y = top + font.line_height - inner.height();
                }
                let content = runs.len() as f32 * font.line_height;
                scroll.y = scroll.y.clamp(0.0, (content - inner.height()).max(0.0));
            } else {
                scroll.y = 0.0;
            }
            state.scroll = scroll;
            scroll
        };

        let map = Rc::new(LineMap {
            lines: runs.clone(),
            origin: inner.origin,
            scroll,
            line_height: font.line_height,
        });
        let keys = Rc::new(KeyContext {
            state: self.state.clone(),
            clipboard: cx.clipboard().clone(),
            on_change: self.on_change.clone(),
            on_commit: self.on_commit.clone(),
            on_cancel: self.on_cancel.clone(),
            read_only: self.read_only,
        });
        let caret_rect = Rect::from_xywh(
            inner.left() - scroll.x + caret_x,
            inner.top() - scroll.y + caret_line as f32 * font.line_height,
            1.0,
            font.line_height,
        );
        let was_focused = focused;
        let select_all = self.select_all_on_focus && !was_focused;

        let press_state = self.state.clone();
        let press_map = map.clone();
        let drag = move |event: DragEvent| {
            if event.phase == DragPhase::End || event.phase == DragPhase::Cancel {
                return None;
            }
            let byte = press_map.byte_at(event.position);
            let mut state = press_state.borrow_mut();
            if event.phase == DragPhase::Start {
                if select_all {
                    state.edit.select_all();
                    return None;
                }
                let extend = event.modifiers.shift();
                state.edit.set_caret(byte, extend);
            } else {
                let anchor = state.edit.anchor();
                state.edit.select(anchor..byte);
            }
            state.touched = true;
            None
        };
        let double_state = self.state.clone();
        let double_map = map.clone();
        let double = move |event: PointerEvent| {
            let byte = double_map.byte_at(event.position);
            let mut state = double_state.borrow_mut();
            state.edit.select_word_at(byte);
            state.touched = true;
            None
        };
        let blur_keys = keys.clone();
        let blur_state = self.state.clone();
        let focus_change = move |gained: bool| {
            if gained {
                blur_state.borrow_mut().touched = true;
                return None;
            }
            let modified = blur_state.borrow().modified;
            if !modified {
                return None;
            }
            match blur_keys.commit() {
                Response::Message(message) => Some(message),
                _ => None,
            }
        };
        let key_keys = keys.clone();
        let text_keys = keys;
        let behavior = Behavior {
            drag: Some(Rc::new(drag)),
            drag_threshold: Some(0.0),
            double_click: Some(Rc::new(double)),
            key: Some(Rc::new(move |key: &KeyEvent| key_keys.handle(key))),
            text: Some(Rc::new(move |text: &str| text_keys.typed(text))),
            focus: Some(self.id),
            focus_change: Some(Rc::new(focus_change)),
            autofocus: self.autofocus,
            cursor: Some(CursorShape::TextInput),
            opaque: true,
            ime_area: focused.then_some(caret_rect),
            ..Behavior::default()
        };
        let interaction = cx.region(bounds, behavior);

        let background = if interaction.hovered && !interaction.focused {
            palette.input_hovered
        } else {
            palette.input_field
        };
        let border = if interaction.focused {
            theme.accent
        } else {
            palette.border
        };
        cx.rect(
            bounds,
            &RectStyle::filled(background)
                .rounded(theme.metrics.radius)
                .bordered(theme.metrics.border, border),
        );

        let content_origin = Point::new(inner.left() - scroll.x, inner.top() - scroll.y);
        let placeholder = self.placeholder.clone().filter(|_| text.is_empty());
        cx.with_clip(inner.outset(0.0), |cx| {
            if let (Some(range), true) = (selection.clone(), focused) {
                for (row, ((start, run), line)) in runs.iter().zip(&ranges).enumerate() {
                    let from = range.start.max(line.start);
                    let to = range.end.min(line.end + 1);
                    if from >= to {
                        continue;
                    }
                    let left = run.caret_x_at_byte(from - start);
                    let right = if to > line.end {
                        run.width + 4.0
                    } else {
                        run.caret_x_at_byte(to - start)
                    };
                    let band = Rect::from_xywh(
                        content_origin.x + left,
                        content_origin.y + row as f32 * font.line_height,
                        right - left,
                        font.line_height,
                    );
                    cx.fill_rect(band, theme.selection);
                }
            }
            for (row, (_, run)) in runs.iter().enumerate() {
                let origin = Point::new(
                    content_origin.x,
                    content_origin.y + row as f32 * font.line_height,
                );
                cx.draw_run(origin, run, palette.text);
            }
            if let Some(hint) = &placeholder {
                cx.draw_text(inner.origin, hint, font, palette.text_disabled);
            }
        });
        if focused {
            let elapsed = now.saturating_sub(self.state.borrow().blink_origin);
            let phase = elapsed.as_millis() / BLINK.as_millis();
            if phase.is_multiple_of(2) && selection.is_none() {
                cx.with_clip(inner.outset(1.0), |cx| {
                    cx.fill_rect(caret_rect, palette.text)
                });
            }
            let origin = self.state.borrow().blink_origin;
            cx.request_wake(origin + BLINK * (phase as u32 + 1));
        }
    }
}
