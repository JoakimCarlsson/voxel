//! The control tree calls: every interface, control and theme lives in one
//! world on this side and is named by a nonzero integer, never a pointer.
//!
//! One entry, `voxel_ui_call`, takes an operation code and a request struct and
//! fills a result struct; the operations are the `OP_` constants below, mirrored
//! by `UiOp` in `engine/ui/ui_native.hpp`. What happens to controls while a call
//! runs (a button pressed, a value changed, a control resized) waits in the world
//! until `voxel_ui_take_notes` hands it to the caller, which raises it as a
//! callback after the call returned, never inside it.
//!
//! Drawing and measuring call back into the caller's canvas through a
//! `UiPainterC` the caller passes, one request at a time; those callbacks must not call this module.
//! The caller owns every pointer, which is read or written during the call and
//! never kept, except the painter, which an interface keeps until it is replaced.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::{Mutex, PoisonError};

use voxel_ui::event::{Event, EventKind};
use voxel_ui::flags::{
    FillMode, FocusMode, GrowDirection, HorizontalAlignment, MouseFilter, Side, SizeFlags,
    StretchMode, VerticalAlignment, preset_anchors,
};
use voxel_ui::kind::{Kind, MenuItem};
use voxel_ui::props::Value;
use voxel_ui::theme::{StyleBox, StyleKind, default_theme};
use voxel_ui::{Color, Handle, Margins, Rect, Theme, Vec2, World};

/// Creates an interface with the theme in `arg`; the result `id` is the
/// interface and `id2` its root control.
const OP_UI_CREATE: u32 = 1;
/// Removes the interface in `id`.
const OP_UI_DESTROY: u32 = 2;
/// Makes the interface in `id` measure and draw through a recording painter,
/// loading the first system font when `arg` is set.
const OP_UI_ENABLE_DRAWING: u32 = 3;
/// Sets the fallback theme of the interface in `id` to the theme in `arg`.
const OP_UI_SET_THEME: u32 = 4;
/// Sets the viewport rectangle to `v[0..4]`.
const OP_UI_SET_VIEWPORT: u32 = 5;
/// Enables or disables input by `arg`.
const OP_UI_SET_INTERACTIVE: u32 = 6;
/// Routes one input event.
const OP_UI_PROCESS_EVENT: u32 = 7;
/// Updates what the interface wants after a batch of events.
const OP_UI_FINISH_EVENTS: u32 = 8;
/// Fits the root to the viewport and lays out when queued.
const OP_UI_UPDATE: u32 = 9;
/// Draws the interface through its painter.
const OP_UI_DRAW: u32 = 10;
/// Hands what the last draw recorded to the renderer in `arg` over a target of
/// `v[0]` by `v[1]` pixels; the result `v[0..3]` are the
/// vertices, indices and commands drawn.
const OP_UI_PRESENT: u32 = 22;
/// Reads how many vertices, indices and commands the last draw recorded into
/// `v[0..3]`.
const OP_UI_DRAW_STATS: u32 = 23;
/// Copies what the last draw recorded into the output buffer: `arg` 0 the
/// vertices, 1 the indices, 2 the commands.
const OP_UI_COPY_DRAW: u32 = 24;
/// Reads the state of the interface: `v[0]` wants the mouse, `v[1]` wants the
/// keyboard, `v[2]` is interactive, `v[3]` has an open popup, `id` is hovered and
/// `id2` focused.
const OP_UI_STATE: u32 = 11;
/// Moves keyboard focus to the control in `arg`, or clears it.
const OP_UI_SET_FOCUS: u32 = 12;
/// Focuses the next control.
const OP_UI_FOCUS_NEXT: u32 = 13;
/// Focuses the previous control.
const OP_UI_FOCUS_PREVIOUS: u32 = 14;
/// Focuses the nearest control toward the side in `arg`.
const OP_UI_FOCUS_DIRECTION: u32 = 15;
/// Finds the control at `v[0..2]`; the result `id`.
const OP_UI_CONTROL_AT: u32 = 16;
/// Opens the popup in `arg` at `v[0..2]`.
const OP_UI_OPEN_POPUP: u32 = 17;
/// Closes the popup in `arg`.
const OP_UI_CLOSE_POPUP: u32 = 18;
/// Closes every popup.
const OP_UI_CLOSE_ALL_POPUPS: u32 = 19;
/// Queues a layout.
const OP_UI_QUEUE_LAYOUT: u32 = 20;
/// Drops what the interface holds of the control in `arg`.
const OP_UI_FORGET: u32 = 21;

/// Creates a control of the kind in `arg`, vertical when `v[0]` is set; the
/// result `id`.
const OP_C_CREATE: u32 = 30;
/// Removes the control in `id` and everything under it.
const OP_C_DESTROY: u32 = 31;
/// Appends the control in `arg` to the parent in `id`.
const OP_C_ADD_CHILD: u32 = 32;
/// Removes the control in `arg` from the parent in `id`; `v[0]` is whether it was
/// a child.
const OP_C_TAKE_CHILD: u32 = 33;
/// Sets the anchor of the side in `arg` to `v[0]`, keeping the offset when `v[1]`.
const OP_C_SET_ANCHOR: u32 = 34;
/// Reads the anchor of the side in `arg` into `v[0]`.
const OP_C_GET_ANCHOR: u32 = 35;
/// Sets the offset of the side in `arg` to `v[0]`.
const OP_C_SET_OFFSET: u32 = 36;
/// Reads the offset of the side in `arg` into `v[0]`.
const OP_C_GET_OFFSET: u32 = 37;
/// Sets the anchors from the preset in `arg`, keeping offsets when `v[0]`.
const OP_C_SET_ANCHORS_PRESET: u32 = 38;
/// Sets the offsets from the preset in `arg` with margin `v[0]`.
const OP_C_SET_OFFSETS_PRESET: u32 = 39;
/// Sets anchors and offsets from the preset in `arg` with margin `v[0]`.
const OP_C_SET_ANCHORS_AND_OFFSETS_PRESET: u32 = 40;
/// Moves the control to `v[0..2]`.
const OP_C_SET_POSITION: u32 = 41;
/// Resizes the control to `v[0..2]`.
const OP_C_SET_SIZE: u32 = 42;
/// Sets the rectangle to `v[0..4]`.
const OP_C_SET_RECT: u32 = 43;
/// Reads position `v[0..2]`, size `v[2..4]` and global position `v[4..6]`.
const OP_C_GET_GEOMETRY: u32 = 44;
/// Sets the custom minimum size to `v[0..2]`.
const OP_C_SET_CUSTOM_MINIMUM: u32 = 45;
/// Reads the custom minimum size into `v[0..2]`.
const OP_C_GET_CUSTOM_MINIMUM: u32 = 46;
/// Reads the combined minimum size into `v[0..2]`.
const OP_C_GET_COMBINED_MINIMUM: u32 = 47;
/// Invalidates the minimum size up the tree and queues a layout.
const OP_C_UPDATE_MINIMUM: u32 = 48;
/// Sets the size flags of the axis in `arg` to `v[0]`.
const OP_C_SET_SIZE_FLAGS: u32 = 49;
/// Reads the size flags of the axis in `arg` into `v[0]`.
const OP_C_GET_SIZE_FLAGS: u32 = 50;
/// Sets the stretch ratio to `v[0]`.
const OP_C_SET_STRETCH: u32 = 51;
/// Reads the stretch ratio into `v[0]`.
const OP_C_GET_STRETCH: u32 = 52;
/// Sets the grow direction of the axis in `arg` to `v[0]`.
const OP_C_SET_GROW: u32 = 53;
/// Shows or hides the control by `v[0]`.
const OP_C_SET_VISIBLE: u32 = 54;
/// Reads whether the control is visible into `v[0]` and visible in the tree into
/// `v[1]`.
const OP_C_GET_VISIBLE: u32 = 55;
/// Sets clipping by `v[0]`.
const OP_C_SET_CLIP: u32 = 56;
/// Reads clipping into `v[0]`.
const OP_C_GET_CLIP: u32 = 57;
/// Sets the modulate to `v[0..4]`.
const OP_C_SET_MODULATE: u32 = 58;
/// Reads the modulate into `v[0..4]` and the effective modulate into `v[4..8]`.
const OP_C_GET_MODULATE: u32 = 59;
/// Sets the mouse filter to `arg`.
const OP_C_SET_MOUSE_FILTER: u32 = 60;
/// Reads the mouse filter into `v[0]`.
const OP_C_GET_MOUSE_FILTER: u32 = 61;
/// Sets the focus mode to `arg`.
const OP_C_SET_FOCUS_MODE: u32 = 62;
/// Reads the focus mode into `v[0]`.
const OP_C_GET_FOCUS_MODE: u32 = 63;
/// Sets the focus neighbour of the side in `arg` to the control in `arg2`.
const OP_C_SET_FOCUS_NEIGHBOR: u32 = 64;
/// Reads the focus neighbour of the side in `arg`; the result `id`.
const OP_C_GET_FOCUS_NEIGHBOR: u32 = 65;
/// Sets the Tab target to the control in `arg2`.
const OP_C_SET_FOCUS_NEXT: u32 = 66;
/// Sets the Shift+Tab target to the control in `arg2`.
const OP_C_SET_FOCUS_PREVIOUS: u32 = 67;
/// Reads the Tab target into `id` and the Shift+Tab target into `id2`.
const OP_C_GET_FOCUS_LINKS: u32 = 68;
/// Gives the control keyboard focus.
const OP_C_GRAB_FOCUS: u32 = 69;
/// Clears keyboard focus when the control holds it.
const OP_C_RELEASE_FOCUS: u32 = 70;
/// Reads whether the control has focus into `v[0]` and is hovered into `v[1]`.
const OP_C_GET_FOCUS_STATE: u32 = 71;
/// Sets the theme of the control to the theme in `arg2`.
const OP_C_SET_THEME: u32 = 72;
/// Sets the theme type variation to the text.
const OP_C_SET_VARIATION: u32 = 73;
/// Overrides a style box named by the text with the style box in `style`.
const OP_C_OVERRIDE_STYLEBOX: u32 = 74;
/// Overrides a colour named by the text with `v[0..4]`.
const OP_C_OVERRIDE_COLOR: u32 = 75;
/// Overrides a constant named by the text with `v[0]`.
const OP_C_OVERRIDE_CONSTANT: u32 = 76;
/// Overrides a font size named by the text with `v[0]`.
const OP_C_OVERRIDE_FONT_SIZE: u32 = 77;
/// Removes every override.
const OP_C_CLEAR_OVERRIDES: u32 = 78;
/// Resolves the style box named by the text into `style`.
const OP_C_THEME_STYLEBOX: u32 = 79;
/// Resolves the colour named by the text into `v[0..4]`.
const OP_C_THEME_COLOR: u32 = 80;
/// Resolves the constant named by the text into `v[0]`.
const OP_C_THEME_CONSTANT: u32 = 81;
/// Resolves the font size named by the text into `v[0]`.
const OP_C_THEME_FONT_SIZE: u32 = 82;
/// Queues a layout of the control's interface.
const OP_C_QUEUE_LAYOUT: u32 = 83;
/// Finds the first descendant named by the text; the result `id`.
const OP_C_FIND: u32 = 84;
/// Reads the parent into the result `id`.
const OP_C_PARENT: u32 = 85;
/// Writes the children as 64-bit names into the output buffer.
const OP_C_CHILDREN: u32 = 86;
/// Names the control by the text.
const OP_C_SET_NAME: u32 = 87;
/// Writes the control's name into the output buffer.
const OP_C_GET_NAME: u32 = 88;
/// Moves the control under the control in `arg`.
const OP_C_REPARENT: u32 = 89;
/// Reads whether the control is `arg` or contains it into `v[0]`.
const OP_C_IS_ANCESTOR: u32 = 90;
/// Sets the property named by the text; `arg` is the value's kind (0 number in
/// `v[0]`, 1 text in `text2`, 2 colour in `v[0..4]`); `v[0]` of the result is
/// whether the control has the property.
const OP_C_SET_PROPERTY: u32 = 91;
/// Reads the property named by the text; the result `id` is the value's kind (0
/// none, 1 number in `v[0]`, 2 text in the output buffer, 3 colour in `v[0..4]`).
const OP_C_GET_PROPERTY: u32 = 92;
/// Makes a control for the component type named by the text; the result `id`,
/// or zero for a type that is not a control.
const OP_C_CREATE_COMPONENT: u32 = 93;
/// Applies the component record in `text2` to the control, for the component
/// type named by the text.
const OP_C_APPLY_RECORD: u32 = 94;
/// Opens a popup at `v[0..2]` when `arg` is 0 and closes it when 1.
const OP_C_POPUP: u32 = 95;

/// Sets the text of a label, button, check box or line edit.
const OP_W_SET_TEXT: u32 = 100;
/// Reads text into the output buffer: `arg` 0 the text, 1 a line edit's
/// placeholder, 2 the title of tab `arg2`, 3 the label of menu row `arg2`.
const OP_W_GET_TEXT: u32 = 101;
/// Sets the alignment of the axis in `arg` to `v[0]` of a label or button.
const OP_W_SET_ALIGNMENT: u32 = 102;
/// Reads the alignment of the axis in `arg` into `v[0]`.
const OP_W_GET_ALIGNMENT: u32 = 103;
/// Sets a texture: `arg` the texture, `v[0..2]` its size.
const OP_W_SET_TEXTURE: u32 = 104;
/// Reads a texture: `id` the texture, `v[0..2]` its size.
const OP_W_GET_TEXTURE: u32 = 105;
/// Sets the stretch mode to `arg`.
const OP_W_SET_STRETCH_MODE: u32 = 106;
/// Reads the stretch mode into `v[0]`.
const OP_W_GET_STRETCH_MODE: u32 = 107;
/// Sets the flip of the axis in `arg` to `v[0]`.
const OP_W_SET_FLIP: u32 = 108;
/// Sets a button's icon: `arg` the texture, `v[0..2]` its size.
const OP_W_SET_ICON: u32 = 109;
/// Disables a button by `v[0]`.
const OP_W_SET_DISABLED: u32 = 110;
/// Sets toggle mode by `v[0]`.
const OP_W_SET_TOGGLE: u32 = 111;
/// Sets a toggle button's state by `v[0]`.
const OP_W_SET_PRESSED: u32 = 112;
/// Reads a button: `v[0]` disabled, `v[1]` toggle, `v[2]` pressed, `v[3]` held and
/// `v[4]` its look.
const OP_W_GET_BUTTON: u32 = 113;
/// Sets the range property in `arg` (0 minimum, 1 maximum, 2 step, 3 page, 4
/// value, 5 ratio) to `v[0]`.
const OP_W_RANGE_SET: u32 = 114;
/// Reads minimum, maximum, step, page, value and ratio into `v[0..6]`.
const OP_W_RANGE_GET: u32 = 115;
/// Sets a progress bar's fill mode to `arg`.
const OP_W_SET_FILL_MODE: u32 = 116;
/// Shows or hides a progress bar's percentage by `v[0]`.
const OP_W_SET_SHOW_PERCENTAGE: u32 = 117;
/// Reads a progress bar's fill mode into `v[0]` and percentage into `v[1]`.
const OP_W_GET_PROGRESS: u32 = 118;
/// Sets the direction of a slider or box by `v[0]`.
const OP_W_SET_VERTICAL: u32 = 119;
/// Reads the direction of a slider, scroll bar or box into `v[0]`.
const OP_W_GET_VERTICAL: u32 = 120;
/// Sets a line edit's placeholder.
const OP_W_SET_PLACEHOLDER: u32 = 121;
/// Sets a line edit flag: `arg` 0 editable, 1 secret, to `v[0]`.
const OP_W_EDIT_SET_FLAG: u32 = 122;
/// Sets a line edit's longest text to `arg`.
const OP_W_EDIT_SET_MAX_LENGTH: u32 = 123;
/// Moves a line edit's caret to `arg`.
const OP_W_EDIT_SET_CARET: u32 = 124;
/// Reads a line edit: `v[0]` caret, `v[1]` has selection, `v[2]` editable, `v[3]`
/// secret.
const OP_W_EDIT_GET: u32 = 125;
/// Selects all of a line edit's text.
const OP_W_EDIT_SELECT_ALL: u32 = 126;
/// Clears a line edit's selection.
const OP_W_EDIT_DESELECT: u32 = 127;
/// Sets a grid's column count to `arg`.
const OP_W_GRID_SET_COLUMNS: u32 = 128;
/// Reads a grid's column count into `v[0]`.
const OP_W_GRID_GET_COLUMNS: u32 = 129;
/// Enables the axis in `arg` of a scroll container by `v[0]`.
const OP_W_SCROLL_SET_ENABLED: u32 = 131;
/// Reads a scroll container: `v[0]` horizontal enabled, `v[1]` vertical enabled,
/// `v[2..4]` the scroll.
const OP_W_SCROLL_GET: u32 = 132;
/// Scrolls a scroll container to `v[0..2]`.
const OP_W_SCROLL_SET: u32 = 133;
/// Sets the title of tab `arg2` to the text.
const OP_W_TAB_SET_TITLE: u32 = 134;
/// Shows tab `arg2`.
const OP_W_TAB_SET_CURRENT: u32 = 135;
/// Reads a tab container: `v[0]` the current tab, `v[1]` the count.
const OP_W_TAB_GET: u32 = 136;
/// Sets whether a click outside closes a popup by `v[0]`.
const OP_W_POPUP_SET_CLOSE_ON_OUTSIDE: u32 = 137;
/// Reads a popup: `v[0]` open, `v[1]` closes on outside click.
const OP_W_POPUP_GET: u32 = 138;
/// Appends a menu row: the text is the label, `text2` the shortcut and `arg` the
/// flags (1 separator, 2 checkable, 4 checked).
const OP_W_MENU_ADD: u32 = 139;
/// Removes every menu row.
const OP_W_MENU_CLEAR: u32 = 140;
/// Disables menu row `arg2` by `v[0]`.
const OP_W_MENU_SET_DISABLED: u32 = 141;
/// Ticks menu row `arg2` by `v[0]`.
const OP_W_MENU_SET_CHECKED: u32 = 142;
/// Reads a menu: `v[0]` the row count and `v[1]` whether row `arg2` is ticked.
const OP_W_MENU_GET: u32 = 143;

/// Creates a theme, the built-in one when `arg` is set; the result `id`.
const OP_T_CREATE: u32 = 150;
/// Removes the theme in `id`.
const OP_T_DESTROY: u32 = 151;
/// Sets a style box: the text is the type, `text2` the name.
const OP_T_SET_STYLEBOX: u32 = 152;
/// Sets a colour to `v[0..4]`.
const OP_T_SET_COLOR: u32 = 153;
/// Sets a constant to `v[0]`.
const OP_T_SET_CONSTANT: u32 = 154;
/// Sets a font size to `v[0]`.
const OP_T_SET_FONT_SIZE: u32 = 155;
/// Sets the base of the type in the text to `text2`.
const OP_T_SET_TYPE_BASE: u32 = 156;
/// Looks a style box up into `style`; the result `id` is one when found.
const OP_T_GET_STYLEBOX: u32 = 157;
/// Looks a colour up into `v[0..4]`; the result `id` is one when found.
const OP_T_GET_COLOR: u32 = 158;
/// Looks a constant up into `v[0]`; the result `id` is one when found.
const OP_T_GET_CONSTANT: u32 = 159;
/// Looks a font size up into `v[0]`; the result `id` is one when found.
const OP_T_GET_FONT_SIZE: u32 = 160;
/// Reads the base of the type in the text into the output buffer.
const OP_T_GET_TYPE_BASE: u32 = 161;
/// Reads whether the theme has the type in the text into `v[0]`.
const OP_T_HAS_TYPE: u32 = 162;
/// Removes every type.
const OP_T_CLEAR: u32 = 163;

/// Reads the minimum size of the style box in `style` into `v[0..2]`.
const OP_S_MINIMUM_SIZE: u32 = 170;
/// Reads the content rectangle of the style box in `style` inside `v[0..4]` into
/// `v[0..4]`.
const OP_S_CONTENT_RECT: u32 = 171;
/// Reads the anchors of the layout preset in `arg` into `v[0..4]`.
const OP_P_PRESET_ANCHORS: u32 = 173;

/// The status of an operation that is not known.
const STATUS_UNKNOWN: i32 = 1;
/// The status of a call that panicked.
const STATUS_PANIC: i32 = 2;
/// The status of a call with a missing pointer.
const STATUS_INVALID: i32 = 3;

/// Mirrors `UiStyleBoxWire`: a style box as floats, with its texture.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StyleBoxC {
    /// The texture of a texture box.
    pub texture: u64,
    /// Kind, colour, border colour, border width, corner radius, content, expand,
    /// texture region and margins, vertical, thickness and the rule's growth.
    pub f: [f32; 32],
}

impl StyleBoxC {
    /// The style box the floats describe.
    fn style(&self) -> StyleBox {
        let f = &self.f;
        let at = |index: usize| f.get(index).copied().unwrap_or(0.0);
        let color =
            |index: usize| Color::new(at(index), at(index + 1), at(index + 2), at(index + 3));
        let margins =
            |index: usize| Margins::new(at(index), at(index + 1), at(index + 2), at(index + 3));
        StyleBox {
            kind: StyleKind::from_index(at(0) as u32),
            color: color(1),
            border_color: color(5),
            border_width: at(9),
            corner_radius: at(10),
            content_margins: margins(11),
            expand_margins: margins(15),
            texture: self.texture,
            texture_region: Rect::new(Vec2::new(at(19), at(20)), Vec2::new(at(21), at(22))),
            texture_margins: margins(23),
            vertical: at(27) != 0.0,
            thickness: at(28),
            grow_begin: at(29),
            grow_end: at(30),
        }
    }

    /// The floats describing a style box.
    fn of(style: &StyleBox) -> Self {
        let mut f = [0.0_f32; 32];
        let mut put = |index: usize, values: &[f32]| {
            for (offset, value) in values.iter().enumerate() {
                if let Some(slot) = f.get_mut(index + offset) {
                    *slot = *value;
                }
            }
        };
        put(0, &[style.kind as u32 as f32]);
        put(
            1,
            &[style.color.r, style.color.g, style.color.b, style.color.a],
        );
        put(
            5,
            &[
                style.border_color.r,
                style.border_color.g,
                style.border_color.b,
                style.border_color.a,
            ],
        );
        put(9, &[style.border_width, style.corner_radius]);
        let m = style.content_margins;
        put(11, &[m.left, m.top, m.right, m.bottom]);
        let m = style.expand_margins;
        put(15, &[m.left, m.top, m.right, m.bottom]);
        let r = style.texture_region;
        put(19, &[r.position.x, r.position.y, r.size.x, r.size.y]);
        let m = style.texture_margins;
        put(23, &[m.left, m.top, m.right, m.bottom]);
        put(
            27,
            &[
                if style.vertical { 1.0 } else { 0.0 },
                style.thickness,
                style.grow_begin,
                style.grow_end,
            ],
        );
        Self {
            texture: style.texture,
            f,
        }
    }
}

/// Mirrors `UiCallWire`: one request.
#[repr(C)]
pub struct UiCallC {
    /// The operation.
    pub op: u32,
    /// Zero.
    pub reserved: u32,
    /// The control, interface or theme the operation is about.
    pub id: u64,
    /// An integer argument.
    pub arg: u64,
    /// A second integer argument.
    pub arg2: u64,
    /// Numeric arguments.
    pub v: [f64; 8],
    /// Text bytes, or null.
    pub text: *const u8,
    /// The length of `text`.
    pub text_length: u64,
    /// More text bytes, or null.
    pub text2: *const u8,
    /// The length of `text2`.
    pub text2_length: u64,
    /// A style box to read or fill, or null.
    pub style: *mut StyleBoxC,
    /// Where text is written, or null.
    pub output: *mut u8,
    /// How many bytes `output` holds.
    pub output_capacity: u64,
}

/// Mirrors `UiResultWire`: one answer.
#[repr(C)]
pub struct UiResultC {
    /// Numeric results.
    pub v: [f64; 8],
    /// A control, interface or theme result.
    pub id: u64,
    /// A second one.
    pub id2: u64,
    /// The full length of the text the call wrote to `output`.
    pub length: u64,
    /// How many notifications wait to be taken.
    pub pending: u64,
}

/// Mirrors `UiNoteWire`: one notification.
#[repr(C)]
pub struct UiNoteC {
    /// The control.
    pub node: u64,
    /// The index the kind uses.
    pub index: u64,
    /// The number the kind uses.
    pub value: f64,
    /// The `NoteKind`.
    pub kind: u32,
    /// The length of the text, which follows in the text buffer.
    pub text_length: u32,
}

/// The one world.
static WORLD: Mutex<Option<World>> = Mutex::new(None);

/// A handle from the integer the caller holds.
fn handle(raw: u64) -> Handle {
    Handle {
        index: (raw & 0xFFFF_FFFF) as u32,
        generation: (raw >> 32) as u32,
    }
}

/// The integer the caller holds for a handle.
fn raw(handle: Handle) -> u64 {
    (u64::from(handle.generation) << 32) | u64::from(handle.index)
}

/// The optional handle an integer names; none for zero.
fn optional(raw: u64) -> Option<Handle> {
    if raw == 0 { None } else { Some(handle(raw)) }
}

/// The bytes a pointer and length describe.
///
/// # Safety
///
/// When `length` is not zero, `pointer` must be valid for reads of `length`
/// bytes for the lifetime `'a`.
unsafe fn bytes<'a>(pointer: *const u8, length: u64) -> &'a [u8] {
    if pointer.is_null() || length == 0 {
        &[]
    } else {
        // SAFETY: guaranteed by the caller.
        unsafe { slice::from_raw_parts(pointer, length as usize) }
    }
}

/// The text of bytes, with anything that is not UTF-8 replaced.
fn string_of(value: &[u8]) -> String {
    String::from_utf8_lossy(value).into_owned()
}

/// Runs `action` on the world, made on first use.
fn with_world<R>(action: impl FnOnce(&mut World) -> R) -> R {
    let mut guard = WORLD.lock().unwrap_or_else(PoisonError::into_inner);
    action(guard.get_or_insert_with(World::new))
}

/// The state a request packs an event into.
fn event_of(call: &UiCallC, text: &[u8]) -> Event {
    let packed = call.arg;
    let flags = (packed >> 24) & 0xFF;
    Event {
        kind: (packed & 0xFF) as u32,
        position: Vec2::new(call.v[0] as f32, call.v[1] as f32),
        local: Vec2::default(),
        relative: Vec2::new(call.v[2] as f32, call.v[3] as f32),
        wheel: Vec2::new(call.v[4] as f32, call.v[5] as f32),
        button: ((packed >> 8) & 0xFF) as u8,
        key: ((packed >> 16) & 0xFF) as u8,
        pressed: flags & 1 != 0,
        repeat: flags & 2 != 0,
        shift: flags & 4 != 0,
        control: flags & 8 != 0,
        alt: flags & 16 != 0,
        text: text.to_vec(),
    }
}

/// Writes text to the call's output buffer and records its full length.
///
/// # Safety
///
/// `output` must be valid for writes of `output_capacity` bytes when not null.
unsafe fn put_text(call: &UiCallC, result: &mut UiResultC, text: &[u8]) {
    result.length = text.len() as u64;
    if call.output.is_null() {
        return;
    }
    let copied = text.len().min(call.output_capacity as usize);
    // SAFETY: guaranteed by the caller.
    let target = unsafe { slice::from_raw_parts_mut(call.output, copied) };
    target.copy_from_slice(text.get(..copied).unwrap_or_default());
}

/// Whether a flag of a request is set.
fn flag(value: f64) -> bool {
    value != 0.0
}

/// The four floats of a rectangle.
fn rect_floats(rect: Rect) -> [f32; 4] {
    [rect.position.x, rect.position.y, rect.size.x, rect.size.y]
}

/// The four floats of a colour.
fn color_floats(color: Color) -> [f32; 4] {
    [color.r, color.g, color.b, color.a]
}

/// The result floats of a colour.
fn put_color(result: &mut UiResultC, offset: usize, color: Color) {
    for (index, value) in color_floats(color).iter().enumerate() {
        if let Some(slot) = result.v.get_mut(offset + index) {
            *slot = f64::from(*value);
        }
    }
}

/// The colour a request holds in its first four numbers.
fn color_of(call: &UiCallC) -> Color {
    Color::new(
        call.v[0] as f32,
        call.v[1] as f32,
        call.v[2] as f32,
        call.v[3] as f32,
    )
}

/// The rectangle a request holds in its first four numbers.
fn rect_of(call: &UiCallC) -> Rect {
    Rect::new(
        Vec2::new(call.v[0] as f32, call.v[1] as f32),
        Vec2::new(call.v[2] as f32, call.v[3] as f32),
    )
}

/// The theme a handle names, to change.
fn theme_mut(world: &mut World, id: u64) -> Option<&mut Theme> {
    world.themes_mut().get_mut(handle(id))
}

/// Sets the stylebox, colour, constant or font size of a theme.
fn set_theme_item(world: &mut World, call: &UiCallC, text: &[u8], text2: &[u8]) {
    let (type_name, name) = (string_of(text), string_of(text2));
    // SAFETY: the caller passes null or a readable style box.
    let style = unsafe { call.style.as_ref() }.map(StyleBoxC::style);
    let Some(theme) = theme_mut(world, call.id) else {
        return;
    };
    match call.op {
        OP_T_SET_STYLEBOX => {
            if let Some(style) = style {
                theme.set_stylebox(&type_name, &name, style);
            }
        }
        OP_T_SET_COLOR => theme.set_color(&type_name, &name, color_of(call)),
        OP_T_SET_CONSTANT => theme.set_constant(&type_name, &name, call.v[0] as f32),
        OP_T_SET_FONT_SIZE => theme.set_font_size(&type_name, &name, call.v[0] as f32),
        _ => theme.set_type_base(&type_name, &name),
    }
}

/// Looks an item up in a theme.
fn get_theme_item(
    world: &World,
    call: &UiCallC,
    result: &mut UiResultC,
    text: &[u8],
    text2: &[u8],
) {
    let (type_name, name) = (string_of(text), string_of(text2));
    let Some(theme) = world.themes().get(handle(call.id)) else {
        return;
    };
    match call.op {
        OP_T_GET_STYLEBOX => {
            if let Some(found) = theme.stylebox(&type_name, &name) {
                // SAFETY: the caller passes null or a writable style box.
                if let Some(target) = unsafe { call.style.as_mut() } {
                    *target = StyleBoxC::of(found);
                    result.id = 1;
                }
            }
        }
        OP_T_GET_COLOR => {
            if let Some(found) = theme.color(&type_name, &name) {
                put_color(result, 0, found);
                result.id = 1;
            }
        }
        OP_T_GET_CONSTANT => {
            if let Some(found) = theme.constant(&type_name, &name) {
                result.v[0] = f64::from(found);
                result.id = 1;
            }
        }
        _ => {
            if let Some(found) = theme.font_size(&type_name, &name) {
                result.v[0] = f64::from(found);
                result.id = 1;
            }
        }
    }
}

/// Copies what an interface last recorded into the call's output buffer.
fn copy_draw(world: &World, call: &UiCallC, result: &mut UiResultC) {
    let Some(list) = world
        .ui(handle(call.id))
        .and_then(|state| state.list.clone())
    else {
        return;
    };
    let mut raw: Vec<u8> = Vec::new();
    list.with_data(|vertices, indices, commands| match call.arg {
        0 => {
            for vertex in vertices {
                for value in vertex
                    .position
                    .iter()
                    .chain(&vertex.uv)
                    .chain(&vertex.rect_center)
                    .chain(&vertex.rect_half)
                {
                    raw.extend_from_slice(&value.to_ne_bytes());
                }
                raw.extend_from_slice(&vertex.color.to_ne_bytes());
                for radius in vertex.radii {
                    raw.extend_from_slice(&radius.to_ne_bytes());
                }
                raw.extend_from_slice(&vertex.stroke.to_ne_bytes());
                raw.extend_from_slice(&vertex.border_color.to_ne_bytes());
                raw.extend_from_slice(&vertex.mode.to_ne_bytes());
            }
        }
        1 => {
            for index in indices {
                raw.extend_from_slice(&index.to_ne_bytes());
            }
        }
        _ => {
            for command in commands {
                for value in command.clip {
                    raw.extend_from_slice(&value.to_ne_bytes());
                }
                raw.extend_from_slice(&command.texture.to_ne_bytes());
                raw.extend_from_slice(&command.first_index.to_ne_bytes());
                raw.extend_from_slice(&command.index_count.to_ne_bytes());
            }
        }
    });
    // SAFETY: the caller's output buffer is writable for its capacity.
    unsafe { put_text(call, result, &raw) };
}

/// Gives a renderer what an interface last recorded.
fn present(world: &mut World, call: &UiCallC, result: &mut UiResultC) {
    let ui = handle(call.id);
    let Some(list) = world.ui(ui).and_then(|state| state.list.clone()) else {
        return;
    };
    let (width, height) = (call.v[0] as u32, call.v[1] as u32);
    list.with_data(|vertices, indices, commands| {
        result.v[0] = vertices.len() as f64;
        result.v[1] = indices.len() as f64;
        result.v[2] = commands.len() as f64;
    });
    let status = list.with_dirty_atlas(|extent, pixels| (extent, pixels.to_vec()));
    let atlas = status
        .as_ref()
        .map(|(extent, pixels)| (*extent, pixels.as_slice()));
    list.with_data(|vertices, indices, commands| {
        super::render::present_interface(
            call.arg,
            (width, height),
            atlas,
            vertices,
            indices,
            commands,
        );
    });
}

/// Runs one interface operation.
fn interface_op(world: &mut World, call: &UiCallC, result: &mut UiResultC) {
    let ui = handle(call.id);
    match call.op {
        OP_UI_CREATE => {
            let created = world.create_ui(optional(call.arg));
            result.id = raw(created);
            result.id2 = world.ui(created).map_or(0, |state| raw(state.root));
        }
        OP_UI_DESTROY => world.destroy_ui(ui),
        OP_UI_ENABLE_DRAWING => {
            let font = if call.arg != 0 {
                voxel_ui::drawlist::find_system_font()
            } else {
                None
            };
            world.enable_drawing(ui, font);
        }
        OP_UI_PRESENT => present(world, call, result),
        OP_UI_COPY_DRAW => copy_draw(world, call, result),
        OP_UI_DRAW_STATS => {
            if let Some(list) = world.ui(ui).and_then(|state| state.list.clone()) {
                list.with_data(|vertices, indices, commands| {
                    result.v[0] = vertices.len() as f64;
                    result.v[1] = indices.len() as f64;
                    result.v[2] = commands.len() as f64;
                });
            }
        }
        OP_UI_SET_THEME => world.set_ui_theme(ui, optional(call.arg)),
        OP_UI_SET_VIEWPORT => world.set_viewport_rect(ui, rect_of(call)),
        OP_UI_SET_INTERACTIVE => world.set_interactive(ui, call.arg != 0),
        OP_UI_FINISH_EVENTS => world.finish_events(ui),
        OP_UI_UPDATE => world.update_ui(ui),
        OP_UI_DRAW => world.draw_ui(ui),
        OP_UI_STATE => {
            if let Some(state) = world.ui(ui) {
                result.v[0] = f64::from(u8::from(state.wants_mouse));
                result.v[1] = f64::from(u8::from(state.wants_keyboard));
                result.v[2] = f64::from(u8::from(state.interactive));
                result.v[3] = f64::from(u8::from(!state.popups.is_empty()));
                result.id = state.hovered.map_or(0, raw);
                result.id2 = state.key_focus.map_or(0, raw);
            }
        }
        OP_UI_SET_FOCUS => world.set_focus(ui, optional(call.arg)),
        OP_UI_FOCUS_NEXT => world.focus_next(ui),
        OP_UI_FOCUS_PREVIOUS => world.focus_previous(ui),
        OP_UI_FOCUS_DIRECTION => world.focus_direction(ui, Side::from_index(call.arg as usize)),
        OP_UI_CONTROL_AT => {
            result.id = world
                .control_at(ui, Vec2::new(call.v[0] as f32, call.v[1] as f32))
                .map_or(0, raw);
        }
        OP_UI_OPEN_POPUP => world.open_popup(
            ui,
            handle(call.arg),
            Vec2::new(call.v[0] as f32, call.v[1] as f32),
        ),
        OP_UI_CLOSE_POPUP => world.close_popup(ui, handle(call.arg)),
        OP_UI_CLOSE_ALL_POPUPS => world.close_all_popups(ui),
        OP_UI_QUEUE_LAYOUT => {
            if let Some(state) = world.ui_mut(ui) {
                state.layout_dirty = true;
            }
        }
        OP_UI_FORGET => world.forget(ui, handle(call.arg)),
        _ => {}
    }
}

/// A reader over a record's bytes.
struct Blob<'a> {
    /// What is left to read.
    rest: &'a [u8],
}

impl Blob<'_> {
    /// The next `count` bytes.
    fn take(&mut self, count: usize) -> Option<&[u8]> {
        let (head, tail) = self.rest.split_at_checked(count)?;
        self.rest = tail;
        Some(head)
    }

    /// The next 32-bit value.
    fn u32(&mut self) -> Option<u32> {
        let bytes = self.take(4)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    }

    /// The next 32-bit float.
    fn f32(&mut self) -> Option<f32> {
        let bytes = self.take(4)?;
        Some(f32::from_le_bytes(bytes.try_into().ok()?))
    }

    /// The next 64-bit float.
    fn f64(&mut self) -> Option<f64> {
        let bytes = self.take(8)?;
        Some(f64::from_le_bytes(bytes.try_into().ok()?))
    }

    /// The next length-prefixed bytes.
    fn bytes(&mut self) -> Option<Vec<u8>> {
        let length = self.u32()? as usize;
        Some(self.take(length)?.to_vec())
    }
}

/// The properties a record's bytes hold: entries of a key, a kind byte (0 number,
/// 1 text, 2 colour, 3 list of texts) and the value.
fn properties_of(raw: &[u8]) -> Vec<(String, Value)> {
    let mut blob = Blob { rest: raw };
    let mut entries = Vec::new();
    while !blob.rest.is_empty() {
        let Some(key) = blob.bytes() else {
            break;
        };
        let Some(kind) = blob.take(1).map(|byte| byte[0]) else {
            break;
        };
        let value = match kind {
            0 => blob.f64().map(Value::Number),
            1 => blob.bytes().map(Value::Text),
            2 => {
                let channels: Option<Vec<f32>> = (0..4).map(|_| blob.f32()).collect();
                channels.map(|c| Value::Color(Color::new(c[0], c[1], c[2], c[3])))
            }
            _ => {
                let count = blob.u32().unwrap_or(0);
                let items: Option<Vec<Vec<u8>>> = (0..count).map(|_| blob.bytes()).collect();
                items.map(Value::List)
            }
        };
        let Some(value) = value else {
            break;
        };
        entries.push((String::from_utf8_lossy(&key).into_owned(), value));
    }
    entries
}

/// Runs one operation on a control's placement, flags, focus or theme.
fn control_op(
    world: &mut World,
    call: &UiCallC,
    result: &mut UiResultC,
    text: &[u8],
    text2: &[u8],
) {
    let node = handle(call.id);
    let v = |index: usize| call.v.get(index).copied().unwrap_or(0.0) as f32;
    let side = Side::from_index(call.arg as usize);
    match call.op {
        OP_C_CREATE => result.id = raw(world.create_control(call.arg as u32, flag(call.v[0]))),
        OP_C_DESTROY => world.destroy_tree(node),
        OP_C_ADD_CHILD => world.add_child(node, handle(call.arg)),
        OP_C_TAKE_CHILD => {
            result.v[0] = f64::from(u8::from(world.take_child(node, handle(call.arg))));
        }
        OP_C_SET_ANCHOR => world.set_anchor(node, side, v(0), flag(call.v[1])),
        OP_C_GET_ANCHOR => {
            result.v[0] = world
                .control(node)
                .map_or(0.0, |control| f64::from(control.anchor[side.index()]));
        }
        OP_C_SET_OFFSET => world.set_offset(node, side, v(0)),
        OP_C_GET_OFFSET => {
            result.v[0] = world
                .control(node)
                .map_or(0.0, |control| f64::from(control.offset[side.index()]));
        }
        OP_C_SET_ANCHORS_PRESET => world.set_anchors_preset(node, call.arg as u32, flag(call.v[0])),
        OP_C_SET_OFFSETS_PRESET => world.set_offsets_preset(node, call.arg as u32, v(0)),
        OP_C_SET_ANCHORS_AND_OFFSETS_PRESET => {
            world.set_anchors_preset(node, call.arg as u32, false);
            world.set_offsets_preset(node, call.arg as u32, v(0));
        }
        OP_C_SET_POSITION => world.set_position(node, Vec2::new(v(0), v(1))),
        OP_C_SET_SIZE => world.set_size(node, Vec2::new(v(0), v(1))),
        OP_C_SET_RECT => world.set_rect(node, rect_of(call)),
        OP_C_GET_GEOMETRY => {
            if let Some(control) = world.control(node) {
                let global = world.global_position(node);
                for (slot, value) in result.v.iter_mut().zip([
                    control.position.x,
                    control.position.y,
                    control.size.x,
                    control.size.y,
                    global.x,
                    global.y,
                ]) {
                    *slot = f64::from(value);
                }
            }
        }
        OP_C_SET_CUSTOM_MINIMUM => {
            let size = Vec2::new(v(0), v(1));
            if let Some(control) = world.control_mut(node) {
                if control.custom_minimum == size {
                    return;
                }
                control.custom_minimum = size;
            }
            world.update_minimum_size(node);
        }
        OP_C_GET_CUSTOM_MINIMUM => {
            if let Some(control) = world.control(node) {
                result.v[0] = f64::from(control.custom_minimum.x);
                result.v[1] = f64::from(control.custom_minimum.y);
            }
        }
        OP_C_GET_COMBINED_MINIMUM => {
            let minimum = world.combined_minimum(node);
            result.v[0] = f64::from(minimum.x);
            result.v[1] = f64::from(minimum.y);
        }
        OP_C_UPDATE_MINIMUM => world.update_minimum_size(node),
        OP_C_SET_SIZE_FLAGS => {
            if let Some(control) = world.control_mut(node) {
                let flags = SizeFlags(call.v[0] as u8);
                if call.arg == 0 {
                    control.h_flags = flags;
                } else {
                    control.v_flags = flags;
                }
            }
            world.queue_layout(node);
        }
        OP_C_GET_SIZE_FLAGS => {
            if let Some(control) = world.control(node) {
                let flags = if call.arg == 0 {
                    control.h_flags
                } else {
                    control.v_flags
                };
                result.v[0] = f64::from(flags.0);
            }
        }
        OP_C_SET_STRETCH => {
            if let Some(control) = world.control_mut(node) {
                control.stretch_ratio = voxel_math::cpp_max(v(0), 0.0);
            }
            world.queue_layout(node);
        }
        OP_C_GET_STRETCH => {
            result.v[0] = world
                .control(node)
                .map_or(0.0, |control| f64::from(control.stretch_ratio));
        }
        OP_C_SET_GROW => {
            if let Some(control) = world.control_mut(node) {
                let grow = GrowDirection::from_index(call.v[0] as u32);
                if call.arg == 0 {
                    control.h_grow = grow;
                } else {
                    control.v_grow = grow;
                }
            }
            world.queue_layout(node);
        }
        OP_C_SET_VISIBLE => world.set_visible(node, flag(call.v[0])),
        OP_C_GET_VISIBLE => {
            result.v[0] = f64::from(u8::from(
                world.control(node).is_some_and(|control| control.visible),
            ));
            result.v[1] = f64::from(u8::from(world.visible_in_tree(node)));
        }
        OP_C_SET_CLIP => {
            if let Some(control) = world.control_mut(node) {
                control.clip_contents = flag(call.v[0]);
            }
        }
        OP_C_GET_CLIP => {
            result.v[0] = f64::from(u8::from(
                world
                    .control(node)
                    .is_some_and(|control| control.clip_contents),
            ));
        }
        OP_C_SET_MODULATE => {
            if let Some(control) = world.control_mut(node) {
                control.modulate = color_of(call);
            }
        }
        OP_C_GET_MODULATE => {
            if let Some(control) = world.control(node) {
                put_color(result, 0, control.modulate);
                put_color(result, 4, world.effective_modulate(node));
            }
        }
        OP_C_SET_MOUSE_FILTER => {
            if let Some(control) = world.control_mut(node) {
                control.mouse_filter = MouseFilter::from_index(call.arg as u32);
            }
        }
        OP_C_GET_MOUSE_FILTER => {
            result.v[0] = world.control(node).map_or(0.0, |control| {
                f64::from(match control.mouse_filter {
                    MouseFilter::Stop => 0_u8,
                    MouseFilter::Pass => 1,
                    MouseFilter::Ignore => 2,
                })
            });
        }
        OP_C_SET_FOCUS_MODE => {
            let mode = FocusMode::from_index(call.arg as u32);
            if let Some(control) = world.control_mut(node) {
                control.focus_mode = mode;
            }
            if mode == FocusMode::None {
                world.release_focus(node);
            }
        }
        OP_C_GET_FOCUS_MODE => {
            result.v[0] = world.control(node).map_or(0.0, |control| {
                f64::from(match control.focus_mode {
                    FocusMode::None => 0_u8,
                    FocusMode::Click => 1,
                    FocusMode::All => 2,
                })
            });
        }
        OP_C_SET_FOCUS_NEIGHBOR => {
            if let Some(control) = world.control_mut(node) {
                control.focus_neighbor[side.index()] = optional(call.arg2);
            }
        }
        OP_C_GET_FOCUS_NEIGHBOR => {
            result.id = world
                .control(node)
                .and_then(|control| control.focus_neighbor[side.index()])
                .map_or(0, raw);
        }
        OP_C_SET_FOCUS_NEXT => {
            if let Some(control) = world.control_mut(node) {
                control.focus_next = optional(call.arg2);
            }
        }
        OP_C_SET_FOCUS_PREVIOUS => {
            if let Some(control) = world.control_mut(node) {
                control.focus_previous = optional(call.arg2);
            }
        }
        OP_C_GET_FOCUS_LINKS => {
            if let Some(control) = world.control(node) {
                result.id = control.focus_next.map_or(0, raw);
                result.id2 = control.focus_previous.map_or(0, raw);
            }
        }
        OP_C_GRAB_FOCUS => world.grab_focus(node),
        OP_C_RELEASE_FOCUS => world.release_focus(node),
        OP_C_GET_FOCUS_STATE => {
            result.v[0] = f64::from(u8::from(world.has_focus(node)));
            result.v[1] = f64::from(u8::from(
                world.control(node).is_some_and(|control| control.hovered),
            ));
        }
        OP_C_SET_THEME => {
            if let Some(control) = world.control_mut(node) {
                control.theme = optional(call.arg2);
            }
            world.propagate_theme_changed(node);
        }
        OP_C_SET_VARIATION => {
            if let Some(control) = world.control_mut(node) {
                control.variation = string_of(text);
            }
            world.propagate_theme_changed(node);
        }
        OP_C_OVERRIDE_STYLEBOX => {
            // SAFETY: the caller passes null or a readable style box.
            if let Some(style) = unsafe { call.style.as_ref() }.map(StyleBoxC::style)
                && let Some(control) = world.control_mut(node)
            {
                control.overrides.styleboxes.insert(string_of(text), style);
            }
            world.notify_theme_changed(node);
        }
        OP_C_OVERRIDE_COLOR => {
            let color = color_of(call);
            if let Some(control) = world.control_mut(node) {
                control.overrides.colors.insert(string_of(text), color);
            }
            world.notify_theme_changed(node);
        }
        OP_C_OVERRIDE_CONSTANT => {
            if let Some(control) = world.control_mut(node) {
                control
                    .overrides
                    .constants
                    .insert(string_of(text), call.v[0] as f32);
            }
            world.notify_theme_changed(node);
        }
        OP_C_OVERRIDE_FONT_SIZE => {
            if let Some(control) = world.control_mut(node) {
                control
                    .overrides
                    .font_sizes
                    .insert(string_of(text), call.v[0] as f32);
            }
            world.notify_theme_changed(node);
        }
        OP_C_CLEAR_OVERRIDES => {
            if let Some(control) = world.control_mut(node) {
                control.overrides = voxel_ui::control::Overrides::default();
            }
            world.notify_theme_changed(node);
        }
        OP_C_THEME_STYLEBOX => {
            let found = world.theme_stylebox(node, &string_of(text));
            // SAFETY: the caller passes null or a writable style box.
            if let Some(target) = unsafe { call.style.as_mut() } {
                *target = StyleBoxC::of(&found);
            }
        }
        OP_C_THEME_COLOR => put_color(result, 0, world.theme_color(node, &string_of(text))),
        OP_C_THEME_CONSTANT => {
            result.v[0] = f64::from(world.theme_constant(node, &string_of(text)));
        }
        OP_C_THEME_FONT_SIZE => {
            result.v[0] = f64::from(world.theme_font_size(node, &string_of(text)));
        }
        OP_C_QUEUE_LAYOUT => world.queue_layout(node),
        OP_C_FIND => result.id = world.find(node, text).map_or(0, raw),
        OP_C_PARENT => {
            result.id = world
                .control(node)
                .and_then(|control| control.parent)
                .map_or(0, raw);
        }
        OP_C_CHILDREN => {
            let mut names = Vec::new();
            if let Some(control) = world.control(node) {
                for child in &control.children {
                    names.extend_from_slice(&raw(*child).to_ne_bytes());
                }
            }
            // SAFETY: the caller's output buffer is writable for its capacity.
            unsafe { put_text(call, result, &names) };
        }
        OP_C_SET_NAME => {
            if let Some(control) = world.control_mut(node) {
                control.name = text.to_vec();
            }
        }
        OP_C_GET_NAME => {
            let name = world
                .control(node)
                .map(|control| control.name.clone())
                .unwrap_or_default();
            // SAFETY: the caller's output buffer is writable for its capacity.
            unsafe { put_text(call, result, &name) };
        }
        OP_C_REPARENT => world.reparent(node, handle(call.arg)),
        OP_C_IS_ANCESTOR => {
            result.v[0] = f64::from(u8::from(world.is_ancestor_of(node, handle(call.arg))));
        }
        OP_C_SET_PROPERTY => {
            let value = match call.arg {
                0 => Value::Number(call.v[0]),
                1 => Value::Text(text2.to_vec()),
                _ => Value::Color(color_of(call)),
            };
            let key = string_of(text);
            result.v[0] = f64::from(u8::from(world.set_property(node, &key, &value)));
        }
        OP_C_GET_PROPERTY => match world.get_property(node, &string_of(text)) {
            None => {}
            Some(Value::Number(number)) => {
                result.id = 1;
                result.v[0] = number;
            }
            Some(Value::Text(found)) => {
                result.id = 2;
                // SAFETY: the caller's output buffer is writable for its capacity.
                unsafe { put_text(call, result, &found) };
            }
            Some(Value::Color(color)) => {
                result.id = 3;
                put_color(result, 0, color);
            }
            Some(Value::List(_)) => {}
        },
        OP_C_CREATE_COMPONENT => {
            if let Some((code, vertical)) = voxel_ui::props::kind_for_component(&string_of(text)) {
                result.id = raw(world.create_control(code, vertical));
            }
        }
        OP_C_APPLY_RECORD => {
            world.apply_record(node, &string_of(text), &properties_of(text2));
        }
        OP_C_POPUP => {
            if let Some(ui) = world.ui_of(node) {
                if call.arg == 0 {
                    world.open_popup(ui, node, Vec2::new(call.v[0] as f32, call.v[1] as f32));
                } else {
                    world.close_popup(ui, node);
                }
            }
        }
        _ => {}
    }
}

/// Runs one operation on a widget.
fn widget_op(world: &mut World, call: &UiCallC, result: &mut UiResultC, text: &[u8], text2: &[u8]) {
    let node = handle(call.id);
    let v = |index: usize| call.v.get(index).copied().unwrap_or(0.0);
    let Some(control) = world.control(node) else {
        return;
    };
    let kind = control.kind.clone();
    match call.op {
        OP_W_SET_TEXT => world.set_text(node, text),
        OP_W_GET_TEXT => {
            let found: Vec<u8> = match (&kind, call.arg) {
                (Kind::Label(data), 0) => data.text.clone(),
                (Kind::Button(data), 0) => data.text.clone(),
                (Kind::CheckBox(data), 0) => data.text.clone(),
                (Kind::LineEdit(data), 0) => data.text.clone(),
                (Kind::LineEdit(data), 1) => data.placeholder.clone(),
                (Kind::Tabs(data), 2) => data
                    .titles
                    .get(call.arg2 as usize)
                    .cloned()
                    .unwrap_or_default(),
                (Kind::PopupMenu(data), 3) => data
                    .items
                    .get(call.arg2 as usize)
                    .map(|item| item.label.clone())
                    .unwrap_or_default(),
                _ => Vec::new(),
            };
            // SAFETY: the caller's output buffer is writable for its capacity.
            unsafe { put_text(call, result, &found) };
        }
        OP_W_SET_ALIGNMENT => {
            let value = v(0) as u32;
            if let Some(control) = world.control_mut(node) {
                match &mut control.kind {
                    Kind::Label(data) => {
                        if call.arg == 0 {
                            data.horizontal = HorizontalAlignment::from_index(value);
                        } else {
                            data.vertical = VerticalAlignment::from_index(value);
                        }
                    }
                    Kind::Button(data) => data.alignment = HorizontalAlignment::from_index(value),
                    _ => {}
                }
            }
        }
        OP_W_GET_ALIGNMENT => {
            result.v[0] = match (&kind, call.arg) {
                (Kind::Label(data), 0) => data.horizontal as u8 as f64,
                (Kind::Label(data), _) => data.vertical as u8 as f64,
                (Kind::Button(data), _) => data.alignment as u8 as f64,
                _ => 0.0,
            };
        }
        OP_W_SET_TEXTURE => {
            if let Some(Kind::TextureRect(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                data.texture = call.arg;
                data.texture_size = Vec2::new(v(0) as f32, v(1) as f32);
            }
            world.update_minimum_size(node);
        }
        OP_W_GET_TEXTURE => {
            if let Kind::TextureRect(data) = &kind {
                result.id = data.texture;
                result.v[0] = f64::from(data.texture_size.x);
                result.v[1] = f64::from(data.texture_size.y);
            }
        }
        OP_W_SET_STRETCH_MODE => {
            if let Some(Kind::TextureRect(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                data.stretch = StretchMode::from_index(call.arg as u32);
            }
            world.update_minimum_size(node);
        }
        OP_W_GET_STRETCH_MODE => {
            if let Kind::TextureRect(data) = &kind {
                result.v[0] = data.stretch as u8 as f64;
            }
        }
        OP_W_SET_FLIP => {
            if let Some(Kind::TextureRect(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                if call.arg == 0 {
                    data.flip_h = flag(v(0));
                } else {
                    data.flip_v = flag(v(0));
                }
            }
        }
        OP_W_SET_ICON => {
            if let Some(Kind::Button(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                data.icon = call.arg;
                data.icon_size = Vec2::new(v(0) as f32, v(1) as f32);
            }
            world.update_minimum_size(node);
        }
        OP_W_SET_DISABLED => world.button_set_disabled(node, flag(v(0))),
        OP_W_SET_TOGGLE => world.button_set_toggle(node, flag(v(0))),
        OP_W_SET_PRESSED => world.button_set_pressed(node, flag(v(0))),
        OP_W_GET_BUTTON => {
            if let Some(base) = kind.button() {
                result.v[0] = f64::from(u8::from(base.disabled));
                result.v[1] = f64::from(u8::from(base.toggle));
                result.v[2] = f64::from(u8::from(base.pressed));
                result.v[3] = f64::from(u8::from(base.held));
            }
        }
        OP_W_RANGE_SET => match call.arg {
            0 => world.range_set_minimum(node, v(0)),
            1 => world.range_set_maximum(node, v(0)),
            2 => world.range_set_step(node, v(0)),
            3 => world.range_set_page(node, v(0)),
            4 => world.range_set_value(node, v(0)),
            _ => world.range_set_ratio(node, v(0)),
        },
        OP_W_RANGE_GET => {
            if let Some(range) = kind.range() {
                result.v[0] = range.minimum;
                result.v[1] = range.maximum;
                result.v[2] = range.step;
                result.v[3] = range.page;
                result.v[4] = range.value;
                result.v[5] = voxel_ui::widgets::range_ratio(range);
            }
        }
        OP_W_SET_FILL_MODE => {
            if let Some(Kind::ProgressBar(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                data.fill = FillMode::from_index(call.arg as u32);
            }
        }
        OP_W_SET_SHOW_PERCENTAGE => {
            if let Some(Kind::ProgressBar(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                data.show_percentage = flag(v(0));
            }
            world.update_minimum_size(node);
        }
        OP_W_GET_PROGRESS => {
            if let Kind::ProgressBar(data) = &kind {
                result.v[0] = data.fill as u8 as f64;
                result.v[1] = f64::from(u8::from(data.show_percentage));
            }
        }
        OP_W_SET_VERTICAL => {
            if let Some(control) = world.control_mut(node) {
                match &mut control.kind {
                    Kind::Slider(data) => data.vertical = flag(v(0)),
                    Kind::Box(data) => {
                        if data.vertical == flag(v(0)) {
                            return;
                        }
                        data.vertical = flag(v(0));
                    }
                    _ => return,
                }
            }
            world.update_minimum_size(node);
        }
        OP_W_GET_VERTICAL => {
            result.v[0] = f64::from(u8::from(match &kind {
                Kind::Slider(data) => data.vertical,
                Kind::ScrollBar(data) => data.vertical,
                Kind::Box(data) => data.vertical,
                _ => false,
            }));
        }
        OP_W_SET_PLACEHOLDER => {
            if let Some(Kind::LineEdit(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                data.placeholder = text.to_vec();
            }
        }
        OP_W_EDIT_SET_FLAG => {
            if let Some(Kind::LineEdit(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                if call.arg == 0 {
                    data.editable = flag(v(0));
                } else {
                    data.secret = flag(v(0));
                }
            }
        }
        OP_W_EDIT_SET_MAX_LENGTH => {
            if let Some(Kind::LineEdit(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                data.max_length = call.arg as usize;
            }
        }
        OP_W_EDIT_SET_CARET => {
            if let Some(mut data) = world.take_line_edit(node) {
                data.caret = (call.arg2 as usize).min(data.text.len());
                world.update_scroll_of(node, &mut data);
                world.put_line_edit(node, data);
            }
        }
        OP_W_EDIT_GET => {
            if let Kind::LineEdit(data) = &kind {
                result.v[0] = data.caret as f64;
                result.v[1] = f64::from(u8::from(data.has_selection()));
                result.v[2] = f64::from(u8::from(data.editable));
                result.v[3] = f64::from(u8::from(data.secret));
            }
        }
        OP_W_EDIT_SELECT_ALL => {
            if let Some(Kind::LineEdit(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                data.select_all();
            }
        }
        OP_W_EDIT_DESELECT => {
            if let Some(Kind::LineEdit(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                data.deselect();
            }
        }
        OP_W_GRID_SET_COLUMNS => {
            if let Some(Kind::Grid(columns)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                let target = (call.arg as u32).max(1);
                if *columns == target {
                    return;
                }
                *columns = target;
            }
            world.update_minimum_size(node);
        }
        OP_W_GRID_GET_COLUMNS => {
            if let Kind::Grid(columns) = &kind {
                result.v[0] = f64::from(*columns);
            }
        }
        OP_W_SCROLL_SET_ENABLED => {
            if let Some(Kind::Scroll(data)) =
                world.control_mut(node).map(|control| &mut control.kind)
            {
                if call.arg == 0 {
                    data.horizontal_enabled = flag(v(0));
                } else {
                    data.vertical_enabled = flag(v(0));
                }
            }
            world.queue_layout(node);
        }
        OP_W_SCROLL_GET => {
            if let Kind::Scroll(data) = &kind {
                result.v[0] = f64::from(u8::from(data.horizontal_enabled));
                result.v[1] = f64::from(u8::from(data.vertical_enabled));
                let scroll = world.scroll_offset(node);
                result.v[2] = f64::from(scroll.x);
                result.v[3] = f64::from(scroll.y);
            }
        }
        OP_W_SCROLL_SET => {
            if let Kind::Scroll(data) = &kind {
                if let Some(bar) = data.horizontal_bar {
                    world.range_set_value(bar, v(0));
                }
                if let Some(bar) = data.vertical_bar {
                    world.range_set_value(bar, v(1));
                }
            }
            world.queue_layout(node);
        }
        OP_W_TAB_SET_TITLE => world.set_tab_title(node, call.arg2 as usize, text),
        OP_W_TAB_SET_CURRENT => world.set_current_tab(node, call.arg2 as usize),
        OP_W_TAB_GET => {
            if let Kind::Tabs(data) = &kind {
                result.v[0] = data.current as f64;
                result.v[1] = world.tab_count(node) as f64;
            }
        }
        OP_W_POPUP_SET_CLOSE_ON_OUTSIDE => {
            if let Some(popup) = world
                .control_mut(node)
                .and_then(|control| control.kind.popup_mut())
            {
                popup.close_on_outside_click = flag(v(0));
            }
        }
        OP_W_POPUP_GET => {
            if let Some(popup) = kind.popup() {
                result.v[0] = f64::from(u8::from(popup.open));
                result.v[1] = f64::from(u8::from(popup.close_on_outside_click));
            }
        }
        OP_W_MENU_ADD => world.menu_add_item(
            node,
            MenuItem {
                label: text.to_vec(),
                shortcut: text2.to_vec(),
                separator: call.arg & 1 != 0,
                disabled: false,
                checked: call.arg & 4 != 0,
                checkable: call.arg & 2 != 0,
            },
        ),
        OP_W_MENU_CLEAR => world.menu_clear(node),
        OP_W_MENU_SET_DISABLED => world.menu_set_disabled(node, call.arg2 as usize, flag(v(0))),
        OP_W_MENU_SET_CHECKED => world.menu_set_checked(node, call.arg2 as usize, flag(v(0))),
        OP_W_MENU_GET => {
            if let Kind::PopupMenu(data) = &kind {
                result.v[0] = data.items.len() as f64;
                result.v[1] = f64::from(u8::from(
                    data.items
                        .get(call.arg2 as usize)
                        .is_some_and(|item| item.checked),
                ));
            }
        }
        _ => {}
    }
}

/// Runs one theme or style box operation.
fn theme_op(world: &mut World, call: &UiCallC, result: &mut UiResultC, text: &[u8], text2: &[u8]) {
    match call.op {
        OP_T_CREATE => {
            let theme = if call.arg != 0 {
                default_theme()
            } else {
                Theme::default()
            };
            result.id = raw(world.themes_mut().insert(theme));
        }
        OP_T_DESTROY => {
            world.themes_mut().remove(handle(call.id));
        }
        OP_T_SET_STYLEBOX | OP_T_SET_COLOR | OP_T_SET_CONSTANT | OP_T_SET_FONT_SIZE
        | OP_T_SET_TYPE_BASE => set_theme_item(world, call, text, text2),
        OP_T_GET_STYLEBOX | OP_T_GET_COLOR | OP_T_GET_CONSTANT | OP_T_GET_FONT_SIZE => {
            get_theme_item(world, call, result, text, text2);
        }
        OP_T_GET_TYPE_BASE => {
            let base = world
                .themes()
                .get(handle(call.id))
                .map(|theme| theme.type_base(&string_of(text)).as_bytes().to_vec())
                .unwrap_or_default();
            // SAFETY: the caller's output buffer is writable for its capacity.
            unsafe { put_text(call, result, &base) };
        }
        OP_T_HAS_TYPE => {
            result.v[0] = f64::from(u8::from(
                world
                    .themes()
                    .get(handle(call.id))
                    .is_some_and(|theme| theme.has_type(&string_of(text))),
            ));
        }
        OP_T_CLEAR => {
            if let Some(theme) = theme_mut(world, call.id) {
                theme.clear();
            }
        }
        OP_S_MINIMUM_SIZE | OP_S_CONTENT_RECT => {
            // SAFETY: the caller passes null or a readable style box.
            let Some(style) = (unsafe { call.style.as_ref() }).map(StyleBoxC::style) else {
                return;
            };
            match call.op {
                OP_S_MINIMUM_SIZE => {
                    let size = style.minimum_size();
                    result.v[0] = f64::from(size.x);
                    result.v[1] = f64::from(size.y);
                }
                OP_S_CONTENT_RECT => {
                    let rect = style.content_rect(rect_of(call));
                    for (slot, value) in result.v.iter_mut().zip(rect_floats(rect)) {
                        *slot = f64::from(value);
                    }
                }
                _ => {}
            }
        }
        OP_P_PRESET_ANCHORS => {
            let anchors = preset_anchors(call.arg as u32);
            result.v[0] = f64::from(anchors.left);
            result.v[1] = f64::from(anchors.top);
            result.v[2] = f64::from(anchors.right);
            result.v[3] = f64::from(anchors.bottom);
        }
        _ => {}
    }
}

/// Runs one operation.
fn dispatch(call: &UiCallC, result: &mut UiResultC) -> i32 {
    // SAFETY: the caller's text pointers are readable for their lengths.
    let (text, text2) = unsafe {
        (
            bytes(call.text, call.text_length),
            bytes(call.text2, call.text2_length),
        )
    };
    with_world(|world| {
        match call.op {
            1..=29 => {
                if call.op == OP_UI_PROCESS_EVENT {
                    let event = event_of(call, text);
                    world.process_event(handle(call.id), &event);
                } else {
                    interface_op(world, call, result);
                }
            }
            30..=99 => control_op(world, call, result, text, text2),
            100..=149 => widget_op(world, call, result, text, text2),
            150..=199 => theme_op(world, call, result, text, text2),
            _ => return STATUS_UNKNOWN,
        }
        result.pending = world.pending_notes() as u64;
        0
    })
}

/// Runs one control tree operation.
///
/// # Safety
///
/// `call` and `result` must be valid, and every pointer in the request must be
/// null or valid for what its operation does with it for the duration of the
/// call. No function of the painter may call this module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_ui_call(call: *const UiCallC, result: *mut UiResultC) -> i32 {
    // SAFETY: guaranteed by the caller.
    let (Some(call), Some(result)) = (unsafe { call.as_ref() }, unsafe { result.as_mut() }) else {
        return STATUS_INVALID;
    };
    result.v = [0.0; 8];
    result.id = 0;
    result.id2 = 0;
    result.length = 0;
    match catch_unwind(AssertUnwindSafe(|| dispatch(call, result))) {
        Ok(status) => status,
        Err(_) => STATUS_PANIC,
    }
}

/// Takes waiting notifications, oldest first, into `notes` with their text
/// appended to `text`, and returns how many were taken. A notification whose text
/// does not fit the remaining room waits for the next call. `remaining` receives
/// how many notifications still wait.
///
/// # Safety
///
/// `notes` must be valid for writes of `note_capacity` entries, `text` for writes
/// of `text_capacity` bytes and `remaining` for a write of one value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_ui_take_notes(
    notes: *mut UiNoteC,
    note_capacity: u64,
    text: *mut u8,
    text_capacity: u64,
    remaining: *mut u64,
) -> u64 {
    if notes.is_null() || note_capacity == 0 {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        with_world(|world| {
            let mut used = 0_usize;
            let mut taken = Vec::new();
            for note in world.peek_notes(note_capacity as usize) {
                if used + note.text.len() > text_capacity as usize {
                    break;
                }
                used += note.text.len();
                taken.push(note.clone());
            }
            world.discard_notes(taken.len());
            // SAFETY: the caller guarantees `remaining` is writable when not null.
            if let Some(slot) = unsafe { remaining.as_mut() } {
                *slot = world.pending_notes() as u64;
            }
            let mut offset = 0_usize;
            for (index, note) in taken.iter().enumerate() {
                // SAFETY: `index` is below the capacity the caller guarantees.
                let target = unsafe { &mut *notes.add(index) };
                *target = UiNoteC {
                    node: raw(note.node),
                    index: note.index,
                    value: note.value,
                    kind: note.kind.code(),
                    text_length: note.text.len() as u32,
                };
                if !note.text.is_empty() && !text.is_null() {
                    // SAFETY: the bytes up to `used` fit the capacity checked above.
                    let out =
                        unsafe { slice::from_raw_parts_mut(text.add(offset), note.text.len()) };
                    out.copy_from_slice(&note.text);
                }
                offset += note.text.len();
            }
            taken.len() as u64
        })
    }))
    .unwrap_or(0)
}

/// The `EventKind` codes the request packs, so the C++ side can assert them.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_ui_event_kind_count() -> u32 {
    EventKind::Text as u32 + 1
}
