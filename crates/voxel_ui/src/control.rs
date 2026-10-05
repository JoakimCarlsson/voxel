//! One rectangle of an interface: how it is placed, sized, picked, focused and
//! themed, and what kind of control it is.

use std::collections::HashMap;

use voxel_slot::Handle;

use crate::flags::{FocusMode, GrowDirection, MouseFilter, SizeFlags};
use crate::geometry::{Color, Vec2};
use crate::kind::Kind;
use crate::theme::StyleBox;

/// The theme items one control overrides for itself alone.
#[derive(Clone, Debug, Default)]
pub struct Overrides {
    /// The style boxes by name.
    pub styleboxes: HashMap<String, StyleBox>,
    /// The colours by name.
    pub colors: HashMap<String, Color>,
    /// The constants by name.
    pub constants: HashMap<String, f32>,
    /// The font sizes by name.
    pub font_sizes: HashMap<String, f32>,
}

/// One rectangle of an interface.
#[derive(Clone, Debug)]
pub struct Control {
    /// The name a search for the control looks it up by.
    pub name: Vec<u8>,
    /// What the control is.
    pub kind: Kind,
    /// The parent, or none for a root and for a control not yet placed.
    pub parent: Option<Handle>,
    /// The children, in drawing order.
    pub children: Vec<Handle>,
    /// The interface the control belongs to, when it is attached to one.
    pub ui: Option<Handle>,
    /// The fraction of the parent each edge is anchored at: left, top, right, bottom.
    pub anchor: [f32; 4],
    /// The pixels of each edge from its anchor.
    pub offset: [f32; 4],
    /// Which way the control grows across when its minimum exceeds its room.
    pub h_grow: GrowDirection,
    /// Which way the control grows down when its minimum exceeds its room.
    pub v_grow: GrowDirection,
    /// The position within the parent, as of the last layout.
    pub position: Vec2,
    /// The size, as of the last layout.
    pub size: Vec2,
    /// The least size the control gets, whatever it holds.
    pub custom_minimum: Vec2,
    /// The larger of the custom and the intrinsic minimum, while it is valid.
    pub minimum_cache: Vec2,
    /// Whether the cached minimum is current.
    pub minimum_valid: bool,
    /// How a container sizes the control across.
    pub h_flags: SizeFlags,
    /// How a container sizes the control down.
    pub v_flags: SizeFlags,
    /// The share of spare room among expanding siblings.
    pub stretch_ratio: f32,
    /// Whether the control and its subtree are drawn and laid out.
    pub visible: bool,
    /// Whether drawing and picking are confined to the rectangle.
    pub clip_contents: bool,
    /// The colour multiplied into the control and everything under it.
    pub modulate: Color,
    /// How the control takes part in pointer routing.
    pub mouse_filter: MouseFilter,
    /// How the control can take keyboard focus.
    pub focus_mode: FocusMode,
    /// The control focus moves to towards each side, instead of the nearest.
    pub focus_neighbor: [Option<Handle>; 4],
    /// The control Tab moves to from this one.
    pub focus_next: Option<Handle>,
    /// The control Shift+Tab moves to from this one.
    pub focus_previous: Option<Handle>,
    /// Whether the pointer is over the control.
    pub hovered: bool,
    /// The theme set on the control.
    pub theme: Option<Handle>,
    /// A theme type searched before the control's own types.
    pub variation: String,
    /// What the control overrides for itself.
    pub overrides: Overrides,
}

impl Control {
    /// A control of a kind, with the defaults its C++ constructor gives it.
    pub fn new(kind: Kind) -> Self {
        Self {
            name: Vec::new(),
            parent: None,
            children: Vec::new(),
            ui: None,
            anchor: [0.0; 4],
            offset: [0.0; 4],
            h_grow: GrowDirection::End,
            v_grow: GrowDirection::End,
            position: Vec2::default(),
            size: Vec2::default(),
            custom_minimum: Vec2::default(),
            minimum_cache: Vec2::default(),
            minimum_valid: false,
            h_flags: SizeFlags::FILL,
            v_flags: SizeFlags::FILL,
            stretch_ratio: 1.0,
            visible: !kind.is_top_level(),
            clip_contents: kind.clips(),
            modulate: Color::default(),
            mouse_filter: kind.mouse_filter(),
            focus_mode: kind.focus_mode(),
            focus_neighbor: [None; 4],
            focus_next: None,
            focus_previous: None,
            hovered: false,
            theme: None,
            variation: String::new(),
            overrides: Overrides::default(),
            kind,
        }
    }
}
