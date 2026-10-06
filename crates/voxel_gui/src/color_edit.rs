//! The colour editor: a swatch that opens a picker, the replacement of
//! `ColorEdit3` and `ColorEdit4`.
//!
//! The swatch shows the colour (the right half over a checkerboard when it
//! has alpha). A click opens a popup with a saturation and value square, a hue
//! bar, an alpha bar when the colour has alpha, a hex field and the original
//! and current colour side by side. Dragging in the square or a bar reports
//! the same [`Gesture`]s as a drag value, with the colour as the value; a
//! click in one, or a hex code committed with Enter, is a single change.

use std::rc::Rc;

use crate::behavior::{Behavior, Interactive};
use crate::color::{Fill, Rgba};
use crate::drag_value::Gesture;
use crate::draw::RectStyle;
use crate::element::{Element, LayoutContext, PaintContext};
use crate::field::{FieldHandle, field, field_state};
use crate::geometry::{Point, Rect, Size};
use crate::input::{CursorShape, DragEvent, DragPhase, FocusId, PointerEvent};
use crate::patch::{Dismiss, paint_dropdown};
use crate::popup::Side;
use crate::states::Shared;
use crate::style::{Length, Style, Styled};

/// The size of the saturation and value square.
const SQUARE: Size = Size::new(170.0, 140.0);
/// The thickness of the hue and alpha bars.
const BAR: f32 = 16.0;
/// The space around and between the parts of the picker.
const GAP: f32 = 8.0;
/// The side of a checkerboard cell.
const CELL: f32 = 6.0;
/// How far the pointer moves before a press in the picker is a drag.
const DRAG_START: f32 = 0.5;

/// A colour from hue, saturation and value, each in `0..=1`, with alpha.
pub fn hsv_to_rgba(hue: f32, saturation: f32, value: f32, alpha: f32) -> Rgba {
    let h = hue.rem_euclid(1.0) * 6.0;
    let sector = h.floor();
    let fraction = h - sector;
    let p = value * (1.0 - saturation);
    let q = value * (1.0 - saturation * fraction);
    let t = value * (1.0 - saturation * (1.0 - fraction));
    let (r, g, b) = match sector as u32 {
        0 => (value, t, p),
        1 => (q, value, p),
        2 => (p, value, t),
        3 => (p, q, value),
        4 => (t, p, value),
        _ => (value, p, q),
    };
    Rgba::new(r, g, b, alpha)
}

/// The hue, saturation and value of a colour, each in `0..=1`. The hue of a
/// grey is zero.
pub fn rgba_to_hsv(color: Rgba) -> (f32, f32, f32) {
    let max = color.r.max(color.g).max(color.b);
    let min = color.r.min(color.g).min(color.b);
    let delta = max - min;
    let hue = if delta <= f32::EPSILON {
        0.0
    } else if max == color.r {
        ((color.g - color.b) / delta).rem_euclid(6.0) / 6.0
    } else if max == color.g {
        ((color.b - color.r) / delta + 2.0) / 6.0
    } else {
        ((color.r - color.g) / delta + 4.0) / 6.0
    };
    let saturation = if max <= f32::EPSILON {
        0.0
    } else {
        delta / max
    };
    (hue, saturation, max)
}

/// A colour as `#RRGGBB`, or `#RRGGBBAA` when `alpha` is set.
pub fn format_hex_color(color: Rgba, alpha: bool) -> String {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    if alpha {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            byte(color.r),
            byte(color.g),
            byte(color.b),
            byte(color.a)
        )
    } else {
        format!(
            "#{:02X}{:02X}{:02X}",
            byte(color.r),
            byte(color.g),
            byte(color.b)
        )
    }
}

/// A colour from `RRGGBB` or `RRGGBBAA`, with or without the `#`. A code
/// without alpha gives `fallback_alpha`.
pub fn parse_hex_color(text: &str, fallback_alpha: f32) -> Option<Rgba> {
    let digits = text.trim().trim_start_matches('#');
    if !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        6 => Some(Rgba::hex(u32::from_str_radix(digits, 16).ok()?).with_alpha(fallback_alpha)),
        8 => Some(Rgba::hexa(u32::from_str_radix(digits, 16).ok()?)),
        _ => None,
    }
}

/// What a colour editor keeps between frames.
pub struct ColorState {
    /// Whether the picker is open.
    open: bool,
    /// The hue of the picker, kept apart because greys have none.
    hue: f32,
    /// The saturation.
    saturation: f32,
    /// The value.
    value: f32,
    /// The alpha.
    alpha: f32,
    /// The colour the picker last agreed with.
    synced: Rgba,
    /// The colour when the picker opened.
    original: Rgba,
    /// The hex field's text.
    hex: FieldHandle,
    /// Whether the drag in progress changed the colour.
    changed: bool,
}

impl Default for ColorState {
    /// A closed editor.
    fn default() -> Self {
        Self {
            open: false,
            hue: 0.0,
            saturation: 0.0,
            value: 0.0,
            alpha: 1.0,
            synced: Rgba::TRANSPARENT,
            original: Rgba::TRANSPARENT,
            hex: field_state("", false),
            changed: false,
        }
    }
}

impl ColorState {
    /// Whether the picker is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The colour the picker shows.
    pub fn picked(&self) -> Rgba {
        hsv_to_rgba(self.hue, self.saturation, self.value, self.alpha)
    }

    /// Takes the hue, saturation, value and alpha of `color`, keeping the hue
    /// when the colour has none.
    fn sync(&mut self, color: Rgba) {
        let (hue, saturation, value) = rgba_to_hsv(color);
        self.saturation = saturation;
        self.value = value;
        if saturation > 0.0 && value > 0.0 {
            self.hue = hue;
        }
        self.alpha = color.a;
        self.synced = color;
    }
}

/// The state of one colour editor, shared with the caller.
pub type ColorHandle = Shared<ColorState>;

/// A fresh, closed colour state.
pub fn color_state() -> ColorHandle {
    ColorHandle::default()
}

/// What a colour editor sends.
type EmitColor<M> = Rc<dyn Fn(Gesture<Rgba>) -> M>;

/// A colour shown as a swatch, edited in a popup.
pub struct ColorEdit<M> {
    /// The name of the editor and, indexed, of the hex field.
    id: FocusId,
    /// The state kept between frames.
    state: ColorHandle,
    /// The colour now.
    color: Rgba,
    /// Whether the colour has alpha.
    alpha: bool,
    /// What the editor sends.
    emit: Option<EmitColor<M>>,
    /// Whether the editor refuses input.
    disabled: bool,
    /// How the swatch is sized in its parent.
    style: Style,
    /// The behaviour the caller added.
    behavior: Behavior<M>,
}

/// A colour editor over `color`; the colour is opaque unless `with_alpha`.
pub fn color_edit<M>(id: FocusId, state: ColorHandle, color: Rgba) -> ColorEdit<M> {
    ColorEdit {
        id,
        state,
        color,
        alpha: false,
        emit: None,
        disabled: false,
        style: Style {
            width: Length::Full,
            ..Style::default()
        },
        behavior: Behavior::default(),
    }
}

impl<M> ColorEdit<M> {
    /// Edits the alpha of the colour too.
    pub fn with_alpha(mut self) -> Self {
        self.alpha = true;
        self
    }

    /// Refuses input and draws the swatch dim.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Sends what `build` makes of every step of an edit.
    pub fn on_gesture(mut self, build: impl Fn(Gesture<Rgba>) -> M + 'static) -> Self {
        self.emit = Some(Rc::new(build));
        self
    }
}

impl<M> Styled for ColorEdit<M> {
    /// How the swatch is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl<M> Interactive<M> for ColorEdit<M> {
    /// The behaviour the caller adds to the swatch.
    fn behavior_mut(&mut self) -> &mut Behavior<M> {
        &mut self.behavior
    }
}

/// Paints a checkerboard in a rectangle, behind colours with alpha.
fn paint_checker<M>(cx: &mut PaintContext<'_, M>, rect: Rect) {
    let light = Rgba::hex(0x9A9AA0);
    let dark = Rgba::hex(0x66666C);
    cx.with_clip(rect, |cx| {
        let columns = (rect.width() / CELL).ceil() as i32;
        let rows = (rect.height() / CELL).ceil() as i32;
        cx.fill_rect(rect, dark);
        for row in 0..rows {
            for column in 0..columns {
                if (row + column) % 2 == 0 {
                    continue;
                }
                let cell = Rect::from_xywh(
                    rect.left() + column as f32 * CELL,
                    rect.top() + row as f32 * CELL,
                    CELL,
                    CELL,
                );
                cx.fill_rect(cell, light);
            }
        }
    });
}

/// Which part of the picker a pointer is working.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Part {
    /// The saturation and value square.
    Square,
    /// The hue bar.
    Hue,
    /// The alpha bar.
    Alpha,
}

/// What a press and drag in the picker do to the colour.
struct PickerCore {
    /// The state.
    state: ColorHandle,
    /// The part this region is.
    part: Part,
    /// Where the part is.
    area: Rect,
}

impl PickerCore {
    /// Moves the picker to a point of the part and returns the colour.
    fn set(&self, at: Point) -> Rgba {
        let across = ((at.x - self.area.left()) / self.area.width().max(1.0)).clamp(0.0, 1.0);
        let down = ((at.y - self.area.top()) / self.area.height().max(1.0)).clamp(0.0, 1.0);
        let mut state = self.state.borrow_mut();
        match self.part {
            Part::Square => {
                state.saturation = across;
                state.value = 1.0 - down;
            }
            Part::Hue => state.hue = down,
            Part::Alpha => state.alpha = across,
        }
        let color = state.picked();
        state.synced = color;
        color
    }

    /// The gesture a step of a drag makes.
    fn drag(&self, event: DragEvent) -> Option<Gesture<Rgba>> {
        match event.phase {
            DragPhase::Start => {
                self.state.borrow_mut().changed = false;
                Some(Gesture::Started)
            }
            DragPhase::Move => {
                let color = self.set(event.position);
                self.state.borrow_mut().changed = true;
                Some(Gesture::Changed(color))
            }
            DragPhase::End => Some(Gesture::Ended {
                committed: self.state.borrow().changed,
            }),
            DragPhase::Cancel => Some(Gesture::Ended { committed: false }),
        }
    }
}

/// The popup of an open colour editor.
struct Picker<M> {
    /// The name of the editor.
    id: FocusId,
    /// The state.
    state: ColorHandle,
    /// Whether the colour has alpha.
    alpha: bool,
    /// What the picker sends.
    emit: Option<EmitColor<M>>,
}

impl<M: 'static> Picker<M> {
    /// The region of a part: drags and clicks set the colour.
    fn part_behavior(&self, part: Part, area: Rect) -> Behavior<M> {
        let core = Rc::new(PickerCore {
            state: self.state.clone(),
            part,
            area,
        });
        let mut behavior = Behavior {
            cursor: Some(CursorShape::Hand),
            opaque: true,
            ..Behavior::default()
        };
        if let Some(emit) = self.emit.clone() {
            let drag_core = core.clone();
            let drag_emit = emit.clone();
            behavior.drag = Some(Rc::new(move |event| {
                drag_core.drag(event).map(|gesture| drag_emit(gesture))
            }));
            behavior.drag_threshold = Some(DRAG_START);
            behavior.click = Some(Rc::new(move |event: PointerEvent| {
                Some(emit(Gesture::Changed(core.set(event.position))))
            }));
        }
        behavior
    }
}

impl<M: 'static> Element<M> for Picker<M> {
    /// The square and bars with the hex row under them.
    fn measure(&mut self, _available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let bars = if self.alpha { BAR + GAP } else { 0.0 };
        Size::new(
            GAP * 3.0 + SQUARE.width + BAR,
            GAP * 3.0 + SQUARE.height + bars + cx.theme.control_height(),
        )
    }

    /// Paints the panel, the square, the bars, the hex field and the previews.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let theme = cx.theme;
        let palette = theme.palette;
        cx.rect(
            bounds,
            &RectStyle::filled(palette.panel_background)
                .rounded(theme.metrics.radius)
                .bordered(theme.metrics.border, palette.border),
        );
        let (hue, saturation, value, alpha, picked, original) = {
            let state = self.state.borrow();
            (
                state.hue,
                state.saturation,
                state.value,
                state.alpha,
                state.picked(),
                state.original,
            )
        };
        let square = Rect::new(Point::new(bounds.left() + GAP, bounds.top() + GAP), SQUARE);
        let hue_bar = Rect::from_xywh(square.right() + GAP, square.top(), BAR, SQUARE.height);
        let full_width = square.width() + GAP + BAR;
        let hue_color = hsv_to_rgba(hue, 1.0, 1.0, 1.0);
        let bar_rect = Rect::from_xywh(square.left(), square.bottom() + GAP, full_width, BAR);
        let mut below = square.bottom() + GAP;

        cx.region(square, self.part_behavior(Part::Square, square));
        cx.fill_rect(square, Fill::Horizontal(Rgba::WHITE, hue_color));
        cx.fill_rect(square, Fill::Vertical(Rgba::TRANSPARENT, Rgba::BLACK));
        let marker = Point::new(
            square.left() + saturation * square.width(),
            square.top() + (1.0 - value) * square.height(),
        );
        cx.with_clip(square, |cx| {
            cx.circle_outline(marker, 6.0, Rgba::BLACK, 1.5);
            cx.circle_outline(marker, 5.0, Rgba::WHITE, 1.5);
        });

        cx.region(hue_bar, self.part_behavior(Part::Hue, hue_bar));
        let segment = hue_bar.height() / 6.0;
        for index in 0..6 {
            let top = hsv_to_rgba(index as f32 / 6.0, 1.0, 1.0, 1.0);
            let bottom = hsv_to_rgba((index + 1) as f32 / 6.0, 1.0, 1.0, 1.0);
            let rect = Rect::from_xywh(
                hue_bar.left(),
                hue_bar.top() + index as f32 * segment,
                hue_bar.width(),
                segment,
            );
            cx.fill_rect(rect, Fill::Vertical(top, bottom));
        }
        let hue_y = hue_bar.top() + hue * hue_bar.height();
        cx.stroke_rect(
            Rect::from_xywh(
                hue_bar.left() - 1.0,
                hue_y - 2.0,
                hue_bar.width() + 2.0,
                4.0,
            ),
            Rgba::WHITE,
            1.5,
            2.0,
        );

        if self.alpha {
            cx.region(bar_rect, self.part_behavior(Part::Alpha, bar_rect));
            paint_checker(cx, bar_rect);
            let solid = picked.with_alpha(1.0);
            cx.fill_rect(bar_rect, Fill::Horizontal(solid.with_alpha(0.0), solid));
            let alpha_x = bar_rect.left() + alpha * bar_rect.width();
            cx.stroke_rect(
                Rect::from_xywh(
                    alpha_x - 2.0,
                    bar_rect.top() - 1.0,
                    4.0,
                    bar_rect.height() + 2.0,
                ),
                Rgba::WHITE,
                1.5,
                2.0,
            );
            below = bar_rect.bottom() + GAP;
        }

        let height = theme.control_height();
        let hex_rect = Rect::from_xywh(square.left(), below, 96.0, height);
        let hex_focus = self.id.indexed(3);
        if !cx.is_focused(hex_focus) {
            let text = format_hex_color(picked, self.alpha);
            let handle = self.state.borrow().hex.clone();
            handle.borrow_mut().edit.set_text(&text);
        }
        let handle = self.state.borrow().hex.clone();
        let mut hex = field::<M>(hex_focus, handle).select_all_on_focus();
        if let Some(emit) = self.emit.clone() {
            let state = self.state.clone();
            hex = hex.on_commit(move |text| {
                let mut state = state.borrow_mut();
                let fallback = state.alpha;
                match parse_hex_color(text, fallback) {
                    Some(color) if color != state.picked() => {
                        state.sync(color);
                        emit(Gesture::Changed(color))
                    }
                    _ => emit(Gesture::Ended { committed: false }),
                }
            });
        }
        hex.paint(hex_rect, cx);

        let preview = Rect::from_xywh(
            hex_rect.right() + GAP,
            below,
            square.right() + GAP + BAR - hex_rect.right() - GAP,
            height,
        );
        let half = preview.width() * 0.5;
        let old = Rect::from_xywh(preview.left(), preview.top(), half, preview.height());
        let new = Rect::from_xywh(preview.left() + half, preview.top(), half, preview.height());
        if self.alpha {
            paint_checker(cx, preview);
        }
        cx.fill_rect(old, original);
        cx.fill_rect(new, picked);
        cx.stroke_rect(preview, palette.border, 1.0, theme.metrics.radius);
    }
}

impl<M: 'static> Element<M> for ColorEdit<M> {
    /// The swatch's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// A frame's height, as wide as the room offered.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let height = cx.theme.control_height();
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ if available.width.is_finite() => available.width,
            _ => height * 2.0,
        };
        Size::new(width, height)
    }

    /// Paints the swatch, and the picker while it is open.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let mut behavior = std::mem::take(&mut self.behavior);
        behavior.cursor = Some(CursorShape::Hand);
        if !self.disabled {
            let state = self.state.clone();
            let color = self.color;
            behavior.click = Some(Rc::new(move |_| {
                let mut state = state.borrow_mut();
                if state.open {
                    state.open = false;
                } else {
                    state.open = true;
                    state.original = color;
                    state.sync(color);
                    state.changed = false;
                }
                None
            }));
        }
        let interaction = cx.region(bounds, behavior);
        let theme = cx.theme;
        let palette = theme.palette;
        let open = self.state.borrow().open && !self.disabled;
        let dim = if self.disabled { 0.5 } else { 1.0 };
        let inner = bounds.inset(theme.metrics.border);
        if self.alpha && self.color.a < 1.0 {
            let half = (inner.width() * 0.5).floor();
            let left = Rect::from_xywh(inner.left(), inner.top(), half, inner.height());
            let right = Rect::from_xywh(
                inner.left() + half,
                inner.top(),
                inner.width() - half,
                inner.height(),
            );
            cx.fill_rect(left, self.color.with_alpha(dim));
            paint_checker(cx, right);
            cx.fill_rect(right, self.color.alpha(dim));
        } else {
            cx.rect(
                inner,
                &RectStyle::filled(self.color.with_alpha(dim)).rounded(theme.metrics.radius),
            );
        }
        let border = if open || interaction.hovered {
            theme.accent
        } else {
            palette.border
        };
        cx.rect(
            bounds,
            &RectStyle::filled(Rgba::TRANSPARENT)
                .rounded(theme.metrics.radius)
                .bordered(theme.metrics.border, border),
        );
        if !open {
            return;
        }
        let synced = self.state.borrow().synced;
        if self.color != synced {
            let color = self.color;
            self.state.borrow_mut().sync(color);
        }
        let mut picker = Picker {
            id: self.id,
            state: self.state.clone(),
            alpha: self.alpha,
            emit: self.emit.clone(),
        };
        let close_state = self.state.clone();
        let dismiss: Dismiss<M> = Rc::new(move || {
            close_state.borrow_mut().open = false;
            None
        });
        paint_dropdown(cx, &mut picker, bounds, Side::Below, 0.0, dismiss);
    }
}
