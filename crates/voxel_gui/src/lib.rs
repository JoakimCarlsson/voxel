//! The editor UI toolkit: composable elements, layout, input routing and
//! text editing, drawn into a `voxel_ui` draw list without a window or device.
//!
//! # Model
//!
//! A screen is a function from the application's state to a tree of
//! [`Element`]s, rebuilt every frame and generic over the application's message
//! type `M`. Elements are measured against the room they are offered and then
//! painted into bounds; while painting they register *regions* with a
//! [`Behavior`] (click, secondary click, double click, drag, hover, wheel, key
//! and text sinks, file drop, focus, tooltip, cursor, drag source and drop
//! target). The [`Gui`] keeps the regions of the last painted frame, routes
//! window events to them with [`Gui::event`] and returns the messages their
//! handlers produced for the application to apply to its state. State that must
//! survive a rebuild and be shared with the element (scroll offsets, split
//! sizes, text being edited, measured bounds) lives in `Rc` cells the
//! application owns: [`ScrollHandle`], [`SplitHandle`], [`FieldHandle`] and
//! [`Bounds`].
//!
//! # A frame
//!
//! ```ignore
//! let mut gui = Gui::<Msg>::new(Theme::dark(Accent::Amber));
//! gui.set_time(now);
//! for event in events { for message in gui.event(&event) { app.update(message); } }
//! let output = gui.frame(logical_size, scale_factor, |theme| app.view(theme));
//! if let Some(update) = gui.take_atlas_update() { upload(update.extent, update.pixels); }
//! render(output);
//! ```
//!
//! `output` is a [`DrawOutput`] in the vertex layout of `voxel_render::UiVertex`;
//! `bytemuck::cast_slice::<u8, UiVertex>(output.vertex_bytes())` hands its
//! vertices to the renderer, with `indices` and `commands` mapped field for
//! field to `UiDrawData`. A target that encodes sRGB on write needs
//! [`Gui::set_linear_output`]. Messages produced by painting itself (an
//! element taking focus when it appears) wait in [`Gui::take_pending`].
//!
//! # Layout
//!
//! [`div`], [`v_flex`] and [`h_flex`] are the one container, a flexbox over the
//! [`Style`] vocabulary of [`Styled`]: lengths ([`Length`]), padding, gap,
//! alignment, justification, `flex_grow`, `flex_shrink`, minimum and maximum
//! sizes, overflow clipping, backgrounds with hover and active variants,
//! borders and per-corner radii. [`Div::when`](Styled::when) applies a setter
//! conditionally. Everything is in logical pixels; the display scale factor is
//! applied when vertices are written. Specialised containers are
//! [`scroll_area`] (vertical, horizontal or both, with scrollbars and wheel
//! routing to the deepest scrollable that can still move), [`split`] with
//! persistent sizes and draggable [`Sash`]es, and [`popup`]/[`anchored`] for
//! overlays.
//!
//! # Input
//!
//! - **Pointer**: the topmost region under the pointer wins, later layers over
//!   earlier ones and later paints over earlier ones; ancestors of the topmost
//!   region count as hovered ([`Interaction::hovered`]).
//! - **Drag**: a region with `on_drag` receives `Start` once the pointer
//!   travelled past the threshold, `Move`s and an `End`; an unmoved press is a
//!   click instead. Regions that are drag sources carry a typed payload with a
//!   [`Ghost`] to a [`Behavior::drop_target`].
//! - **Focus**: [`FocusId`] names a focusable region across rebuilds; Tab and
//!   Shift+Tab traverse them in paint order, Enter and Space click the focused
//!   one, and key and text sinks see keys and typing first.
//! - **Shortcuts**: [`Gui::set_shortcuts`] matches [`Modifiers`] and
//!   [`PhysicalKey`] after the focused sink, never stealing plain keys from a
//!   text field.
//! - **Popups**: a press outside a popup (and outside the control that opened
//!   it) or Escape sends its dismiss message; the press is swallowed.
//! - **Hooks for the host**: [`Gui::cursor`], [`Gui::wants_keyboard`],
//!   [`Gui::wants_pointer`], [`Gui::overlay_rects`] (areas to cut out of an
//!   embedded window), [`Gui::text_input_area`] and [`Gui::next_wake`].
//!
//! # Text
//!
//! [`TextSystem`] shapes with the embedded Inter and Lucide fonts over the
//! `voxel_ui` atlas, caches shaped runs, gives per-character carets and wraps
//! and truncates. [`icons`] holds Lucide glyph constants. [`TextEdit`] is the
//! single and multi-line editing model (caret, selection, word movement, undo)
//! and [`field`] the widget over it. [`canvas`] is an element painted by a
//! closure over the [`PaintContext`], for lines, polylines, circles, triangles,
//! rectangles, text and clips.
//!
//! # Widgets
//!
//! This crate carries only the core and the basics that prove it: [`text`],
//! [`icon`], [`button`], [`icon_button`], [`checkbox`] and [`field`]. Further widgets are built
//! on [`Div`], [`Behavior`] and [`PaintContext`] the same way.
//!
//! Modules:
//!
//! - `geometry`, `color`, `theme`, `style`: the value vocabulary
//! - `text`, `icons`: shaping, measurement and the icon font
//! - `draw`: the draw list that writes `voxel_ui` vertices
//! - `element`, `behavior`, `region`: the element trait, contexts and regions
//! - `div`, `label`, `canvas`, `scroll`, `split`, `popup`, `measured`: containers and basics
//! - `input`, `gui`: events, focus, shortcuts and the driver
//! - `edit`, `field`: text editing
//! - `widgets`: button and checkbox

mod behavior;
mod canvas;
mod color;
mod div;
mod draw;
mod edit;
mod element;
mod field;
mod geometry;
mod gui;
pub mod icons;
mod input;
mod label;
mod measured;
mod popup;
mod region;
mod scroll;
mod split;
mod style;
mod text;
mod theme;
mod widgets;

mod color_edit;
mod combo;
mod controls;
mod drag_value;
mod header;
mod log_view;
mod number_format;
mod paint_kit;
mod patch;
mod slider;
mod states;
mod table;
mod tree;
mod tree_model;
mod virtual_list;

mod dock;
mod dock_format;
mod dock_view;
mod menu;
mod modal;
mod tabs;

#[cfg(test)]
mod shell_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod widget_tests;

pub use behavior::{
    Accepts, Behavior, DragSource, DropTarget, Ghost, Handler, Interactive, OnDrop, Sink, TextSink,
};
pub use canvas::{Canvas, canvas};
pub use color::{Fill, Rgba};
pub use color_edit::{
    ColorEdit, ColorHandle, ColorState, color_edit, color_state, format_hex_color, hsv_to_rgba,
    parse_hex_color, rgba_to_hsv,
};
pub use combo::{Combo, ComboHandle, ComboItem, ComboState, combo, combo_state, filter_items};
pub use controls::{
    CheckRow, ProgressBar, Selectable, Separator, SeparatorText, Spinner, ToggleButton,
    TooltipWrap, check_row, progress_bar, row_height, selectable, separator, separator_text,
    separator_vertical, spinner, toggle_button, toggle_label, tooltip,
};
pub use div::{Div, div, h_flex, v_flex};
pub use dock::{
    BuildId, ClosedPanel, DockBuilder, DockError, DockLayout, DockLimits, DockMsg, DockNode,
    DockState, DockTarget, EDGE_SHARE, Edge, LAYOUT_VERSION, NodeId, OUTER_SHARE, PanelId,
    ReopenHint, editor_layout, split_ratio,
};
pub use dock_view::{
    DockPanel, DockView, DropZone, dock_view, dock_view_with, drop_zone, window_preview,
    window_zone, zone_preview,
};
pub use drag_value::{
    DragHandle, DragState, DragValue, Gesture, ValueRange, VectorDrag, drag_state, drag_value,
    vector_drag,
};
pub use draw::{DrawList, DrawOutput, Foreign, RectStyle};
pub use edit::{EditOutcome, TextEdit};
pub use element::{
    Element, Empty, InputView, Interaction, IntoElement, LayoutContext, PaintContext,
};
pub use field::{Field, FieldHandle, FieldState, field, field_state};
pub use geometry::{Axis, Corners, Edges, Point, Rect, Size};
pub use gui::{AtlasUpdate, Gui};
pub use header::{CollapsingHeader, collapsing_header};
pub use input::{
    Clipboard, CursorShape, DragEvent, DragPhase, FileDropEvent, FocusId, KeyEvent, Modifiers,
    ModifiersExt, MouseButton, PhysicalKey, PointerEvent, Response, Shortcut, WheelEvent,
};
pub use label::{Icon, Scale, Text, TextAlign, Tone, icon, text};
pub use log_view::{LogHandle, LogLine, LogView, LogViewState, TextPoint, log_state, log_view};
pub use measured::{Bounds, Measured, bounds_cell, measured};
pub use menu::{
    ContextMenu, Menu, MenuAction, MenuBar, MenuHandle, MenuItem, MenuNav, MenuState, SubMenu,
    context_menu, menu, menu_bar, menu_item, menu_separator, menu_state, status_bar,
    status_divider, status_text, submenu,
};
pub use modal::{Dialog, Verdict, dialog};
pub use number_format::NumberFormat;
pub use patch::{Patched, patched};
pub use popup::{Anchored, Placement, Popup, Side, anchored, place, popup};
pub use scroll::{ScrollArea, ScrollAxes, ScrollHandle, ScrollState, scroll_area, scroll_state};
pub use slider::{Slider, slider};
pub use split::{
    PaneSize, Sash, Split, SplitHandle, SplitState, drag_sash, resolve_sizes, sash, split,
    split_state,
};
pub use states::{Shared, States};
pub use style::{Align, Justify, Length, Style, Styled};
pub use table::{
    Column, ColumnWidth, PropertyRow, PropertyTable, Table, TableHandle, TableRow, TableState,
    property_row, property_span, property_table, resolve_widths, table, table_row, table_state,
};
pub use tabs::{
    TabBar, TabDrag, TabItem, TabsHandle, TabsState, insertion_index, reorder_target, tab_bar,
    tab_rects, tab_widths, tabs_state,
};
pub use text::{FontFamily, FontStyle, ShapedGlyph, ShapedRun, TextSystem, interface_font};
pub use theme::{Accent, Metrics, Palette, Theme, TypeScale};
pub use tree::{
    RowList, RowZone, RowZones, TreeRow, reveal_row, row_list, row_zone, tree_row, tree_row_height,
};
pub use tree_model::{ExpandState, TreeItem, TreeKey, TreeModel, TreeSelection, TreeStep};
pub use virtual_list::{VirtualList, virtual_list, visible_rows};
pub use widgets::{Button, Checkbox, button, checkbox, icon_button};
