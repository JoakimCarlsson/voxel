//! The game-facing control tree: rectangles placed by anchors and containers,
//! styled by themes, laid out, routed and drawn without a window or a device.
//!
//! Every control of every interface lives in one [`World`] and is named by a
//! handle, so a control can be made before it is placed. An interface owns a
//! root control that fills a viewport; [`World::update_ui`] lays the tree out,
//! [`World::draw_ui`] draws it through a [`Painter`], and
//! [`World::process_event`] routes an input event to the controls. What
//! happens to a control is recorded as a [`Note`] for the owner to take.
//!
//! Modules:
//!
//! - `geometry`: points, rectangles, colours and margins
//! - `flags`: how controls are sized, picked and focused
//! - `event`: input events in and notifications out
//! - `theme`: style boxes, colours and constants by type, and the built-in theme
//! - `painter`: what a tree draws and measures with
//! - `truetype`: a TrueType reader and glyph rasteriser
//! - `drawlist`: the glyph atlas and the painter that records draw data
//! - `kind`: what a control is and the state of each kind
//! - `control`: one rectangle of an interface
//! - `world`: every control, interface and theme
//! - `tree`: parents, children and theme lookup
//! - `arrange`: anchors, minimum sizes and containers
//! - `widgets`: changing what widgets hold
//! - `paint`: drawing each kind
//! - `props`: properties by name, and applying an authored record
//! - `input`: what each kind does with an event
//! - `routing`: hover, capture, focus and popups

pub mod arrange;
pub mod control;
pub mod drawlist;
pub mod event;
pub mod flags;
pub mod geometry;
pub mod input;
pub mod kind;
pub mod paint;
pub mod painter;
pub mod props;
pub mod routing;
pub mod theme;
pub mod tree;
pub mod truetype;
pub mod widgets;
pub mod world;

pub use voxel_slot::Handle;

pub use control::Control;
pub use event::{Event, EventKind, Note, NoteKind};
pub use flags::{
    FillMode, FocusMode, GrowDirection, HorizontalAlignment, MouseFilter, PresetAnchors, Side,
    SizeFlags, StretchMode, VerticalAlignment, preset_anchors,
};
pub use geometry::{Color, Margins, Rect, Vec2};
pub use kind::{Kind, MenuItem, new_kind};
pub use painter::{FontMetrics, NullPainter, Painter};
pub use theme::{StyleBox, StyleKind, Theme, default_theme, empty_style, flat_style};
pub use world::{UiState, World};
