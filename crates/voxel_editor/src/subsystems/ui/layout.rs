//! The anchor and offset layout of a UI control: reading and writing it on a
//! component record, resolving it to a rectangle, dragging its sides and anchors,
//! presets, snapping and the letterboxed placement of the interface in a panel.

use voxel_document::{ComponentRecord, PropertyType, PropertyValue};
use voxel_ui::flags::{Side, preset_anchors};
use voxel_ui::geometry::{Rect, Vec2};

/// How many sides a rectangle has.
pub const SIDE_COUNT: usize = 4;
/// The index of the left side.
pub const SIDE_LEFT: usize = 0;
/// The index of the top side.
pub const SIDE_TOP: usize = 1;
/// The index of the right side.
pub const SIDE_RIGHT: usize = 2;
/// The index of the bottom side.
pub const SIDE_BOTTOM: usize = 3;

/// The preset key stored when a layout matches no named preset.
pub const CUSTOM_PRESET: &str = "custom";

/// The property keys of the four anchors, by side index.
const ANCHOR_KEYS: [&str; SIDE_COUNT] =
    ["anchor_left", "anchor_top", "anchor_right", "anchor_bottom"];
/// The property keys of the four offsets, by side index.
const OFFSET_KEYS: [&str; SIDE_COUNT] =
    ["offset_left", "offset_top", "offset_right", "offset_bottom"];

/// The anchors and pixel offsets of a control's four sides, indexed by the
/// `SIDE_*` constants.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ControlLayout {
    /// The anchor of each side, as a fraction of the parent.
    pub anchors: [f32; SIDE_COUNT],
    /// The pixel offset of each side from its anchor.
    pub offsets: [f32; SIDE_COUNT],
}

/// A named anchor layout, in the order the engine lists them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum LayoutPreset {
    /// Anchored to the top left corner.
    TopLeft,
    /// Anchored to the top right corner.
    TopRight,
    /// Anchored to the bottom left corner.
    BottomLeft,
    /// Anchored to the bottom right corner.
    BottomRight,
    /// Anchored to the middle of the left edge.
    CenterLeft,
    /// Anchored to the middle of the top edge.
    CenterTop,
    /// Anchored to the middle of the right edge.
    CenterRight,
    /// Anchored to the middle of the bottom edge.
    CenterBottom,
    /// Anchored to the centre.
    Center,
    /// Stretched along the left edge.
    LeftWide,
    /// Stretched along the top edge.
    TopWide,
    /// Stretched along the right edge.
    RightWide,
    /// Stretched along the bottom edge.
    BottomWide,
    /// Stretched across the vertical middle.
    VCenterWide,
    /// Stretched across the horizontal middle.
    HCenterWide,
    /// Stretched over the whole parent.
    FullRect,
}

/// A layout preset with its stored key and display label.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PresetChoice {
    /// The preset.
    pub preset: LayoutPreset,
    /// The key stored in the `preset` property.
    pub key: &'static str,
    /// The label shown in the menu.
    pub label: &'static str,
}

/// Builds one entry of the preset menu.
const fn choice(preset: LayoutPreset, key: &'static str, label: &'static str) -> PresetChoice {
    PresetChoice { preset, key, label }
}

/// Every layout preset in menu order.
const PRESETS: [PresetChoice; 16] = [
    choice(LayoutPreset::TopLeft, "top_left", "Top left"),
    choice(LayoutPreset::CenterTop, "center_top", "Centre top"),
    choice(LayoutPreset::TopRight, "top_right", "Top right"),
    choice(LayoutPreset::CenterLeft, "center_left", "Centre left"),
    choice(LayoutPreset::Center, "center", "Centre"),
    choice(LayoutPreset::CenterRight, "center_right", "Centre right"),
    choice(LayoutPreset::BottomLeft, "bottom_left", "Bottom left"),
    choice(LayoutPreset::CenterBottom, "center_bottom", "Centre bottom"),
    choice(LayoutPreset::BottomRight, "bottom_right", "Bottom right"),
    choice(LayoutPreset::LeftWide, "left_wide", "Left wide"),
    choice(LayoutPreset::TopWide, "top_wide", "Top wide"),
    choice(LayoutPreset::RightWide, "right_wide", "Right wide"),
    choice(LayoutPreset::BottomWide, "bottom_wide", "Bottom wide"),
    choice(LayoutPreset::VCenterWide, "vcenter_wide", "Centre wide"),
    choice(LayoutPreset::HCenterWide, "hcenter_wide", "Middle wide"),
    choice(LayoutPreset::FullRect, "full_rect", "Full rect"),
];

/// Lists every layout preset in menu order.
pub fn preset_choices() -> &'static [PresetChoice] {
    &PRESETS
}

/// Picks the parent extent that a side's anchor scales: the width for left and
/// right, the height for top and bottom.
fn axis_size(parent_size: Vec2, side: usize) -> f32 {
    if side.is_multiple_of(2) {
        parent_size.x
    } else {
        parent_size.y
    }
}

/// Fits a reference-sized area inside a panel, centred and preserving aspect
/// ratio; a non-positive reference axis returns the whole panel.
pub fn letterboxed_rect(panel_position: Vec2, panel_size: Vec2, reference: Vec2) -> Rect {
    if reference.x <= 0.0 || reference.y <= 0.0 {
        return Rect::new(panel_position, panel_size);
    }
    let scale = (panel_size.x / reference.x).min(panel_size.y / reference.y);
    let size = reference * scale;
    Rect::new(panel_position + ((panel_size - size) * 0.5), size)
}

/// The number stored under a key, or zero when absent or not a float.
fn property_float(record: &ComponentRecord, key: &str) -> f32 {
    record
        .properties
        .iter()
        .find(|entry| entry.key == key)
        .filter(|entry| entry.value.kind == PropertyType::Float)
        .map_or(0.0, |entry| entry.value.number)
}

/// The text stored under a key when it is a string or an enum.
fn property_text<'a>(record: &'a ComponentRecord, key: &str) -> Option<&'a str> {
    record
        .properties
        .iter()
        .find(|entry| entry.key == key)
        .filter(|entry| matches!(entry.value.kind, PropertyType::String | PropertyType::Enum))
        .map(|entry| entry.value.text.as_str())
}

/// Stores a value under a key, replacing an existing entry in place.
fn set_property(record: &mut ComponentRecord, key: &str, value: PropertyValue) {
    if let Some(entry) = record.properties.iter_mut().find(|entry| entry.key == key) {
        entry.value = value;
        return;
    }
    record.properties.push(voxel_document::PropertyEntry {
        key: key.to_string(),
        value,
    });
}

/// The four anchors of a preset.
fn anchors_of(preset: LayoutPreset) -> [f32; SIDE_COUNT] {
    let anchors = preset_anchors(preset as u32);
    [anchors.left, anchors.top, anchors.right, anchors.bottom]
}

/// Reads the layout of a UI component record; anchors come from the preset when
/// it names a known one.
pub fn layout_of(record: &ComponentRecord) -> ControlLayout {
    let mut layout = ControlLayout::default();
    let key = property_text(record, "preset").unwrap_or(CUSTOM_PRESET);
    if let Some(found) = PRESETS.iter().find(|choice| choice.key == key) {
        layout.anchors = anchors_of(found.preset);
    } else {
        for (anchor, key) in layout.anchors.iter_mut().zip(ANCHOR_KEYS) {
            *anchor = property_float(record, key);
        }
    }
    for (offset, key) in layout.offsets.iter_mut().zip(OFFSET_KEYS) {
        *offset = property_float(record, key);
    }
    layout
}

/// Writes a layout and the preset key it was made from into a UI component
/// record.
pub fn write_layout(record: &mut ComponentRecord, layout: &ControlLayout, preset: &str) {
    let mut key = PropertyValue::of_kind(PropertyType::Enum);
    key.text = preset.to_string();
    set_property(record, "preset", key);
    for side in 0..SIDE_COUNT {
        let mut anchor = PropertyValue::of_kind(PropertyType::Float);
        anchor.number = layout.anchors[side];
        set_property(record, ANCHOR_KEYS[side], anchor);
        let mut offset = PropertyValue::of_kind(PropertyType::Float);
        offset.number = layout.offsets[side];
        set_property(record, OFFSET_KEYS[side], offset);
    }
}

/// Resolves a layout to a rectangle relative to its parent's origin.
pub fn rect_of(layout: &ControlLayout, parent_size: Vec2) -> Rect {
    let mut edges = [0.0_f32; SIDE_COUNT];
    for (side, edge) in edges.iter_mut().enumerate() {
        *edge = layout.offsets[side] + (layout.anchors[side] * axis_size(parent_size, side));
    }
    Rect::new(
        Vec2::new(edges[SIDE_LEFT], edges[SIDE_TOP]),
        Vec2::new(
            edges[SIDE_RIGHT] - edges[SIDE_LEFT],
            edges[SIDE_BOTTOM] - edges[SIDE_TOP],
        ),
    )
}

/// A pointer movement in pixels and which sides it moves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OffsetDrag {
    /// The movement.
    pub amount: Vec2,
    /// Whether the left side moves.
    pub left: bool,
    /// Whether the top side moves.
    pub top: bool,
    /// Whether the right side moves.
    pub right: bool,
    /// Whether the bottom side moves.
    pub bottom: bool,
}

/// Moves the selected sides of a layout by changing their offsets.
pub fn offset_dragged(layout: &ControlLayout, drag: &OffsetDrag) -> ControlLayout {
    let mut result = *layout;
    if drag.left {
        result.offsets[SIDE_LEFT] += drag.amount.x;
    }
    if drag.right {
        result.offsets[SIDE_RIGHT] += drag.amount.x;
    }
    if drag.top {
        result.offsets[SIDE_TOP] += drag.amount.y;
    }
    if drag.bottom {
        result.offsets[SIDE_BOTTOM] += drag.amount.y;
    }
    result
}

/// Moves one anchor, clamped to 0 to 1, while compensating the offset so the
/// control stays where it is.
pub fn anchor_dragged(
    layout: &ControlLayout,
    side: Side,
    value: f32,
    parent_size: Vec2,
) -> ControlLayout {
    let index = side.index();
    let mut result = *layout;
    let clamped = value.clamp(0.0, 1.0);
    result.anchors[index] = clamped;
    result.offsets[index] += (layout.anchors[index] - clamped) * axis_size(parent_size, index);
    result
}

/// Builds the layout of a preset for a control of a given size, keeping a margin
/// from the parent edges.
pub fn preset_layout(preset: LayoutPreset, size: Vec2, margin: f32) -> ControlLayout {
    let mut layout = ControlLayout {
        anchors: anchors_of(preset),
        offsets: [0.0; SIDE_COUNT],
    };
    let extent = [size.x, size.y];
    for (axis, length) in extent.into_iter().enumerate() {
        let begin = layout.anchors[axis];
        let end = layout.anchors[axis + 2];
        if begin != end {
            layout.offsets[axis] = margin;
            layout.offsets[axis + 2] = -margin;
        } else if begin == 0.0 {
            layout.offsets[axis] = margin;
            layout.offsets[axis + 2] = margin + length;
        } else if begin == 1.0 {
            layout.offsets[axis] = -margin - length;
            layout.offsets[axis + 2] = -margin;
        } else {
            layout.offsets[axis] = -length * 0.5;
            layout.offsets[axis + 2] = length * 0.5;
        }
    }
    layout
}

/// Whether and how strongly dragged edges snap to a grid or to guides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapSettings {
    /// Whether edges snap to the grid.
    pub grid: bool,
    /// The grid spacing.
    pub step: f32,
    /// Whether edges snap to guides.
    pub guides: bool,
    /// The largest distance at which an edge snaps to a guide.
    pub threshold: f32,
}

impl Default for SnapSettings {
    /// Guides on, grid off, an eight unit step and a six unit threshold.
    fn default() -> Self {
        Self {
            grid: false,
            step: 8.0,
            guides: true,
            threshold: 6.0,
        }
    }
}

/// The correction to apply to a dragged edge and the line it snapped to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SnapResult {
    /// The correction.
    pub delta: f32,
    /// The line snapped to.
    pub line: f32,
    /// Whether the line is a guide rather than a grid line.
    pub guided: bool,
}

/// Finds the smallest correction snapping an edge to a guide candidate, or else
/// to the grid; a zero delta when nothing snaps.
pub fn snap_axis(edges: &[f32], candidates: &[f32], settings: &SnapSettings) -> SnapResult {
    let mut best = SnapResult::default();
    if settings.guides {
        let mut distance = settings.threshold;
        for &edge in edges {
            for &candidate in candidates {
                let delta = candidate - edge;
                if delta.abs() < distance {
                    distance = delta.abs();
                    best = SnapResult {
                        delta,
                        line: candidate,
                        guided: true,
                    };
                }
            }
        }
    }
    if best.guided || !settings.grid || settings.step <= 0.0 {
        return best;
    }
    let mut distance = f32::MAX;
    for &edge in edges {
        let target = (edge / settings.step).round() * settings.step;
        let delta = target - edge;
        if delta.abs() < distance {
            distance = delta.abs();
            best = SnapResult {
                delta,
                line: target,
                guided: false,
            };
        }
    }
    best
}

/// Appends the start, centre and end positions of a rectangle on each axis.
pub fn gather_edges(rect: &Rect, horizontal: &mut Vec<f32>, vertical: &mut Vec<f32>) {
    horizontal.push(rect.left());
    horizontal.push(rect.center().x);
    horizontal.push(rect.right());
    vertical.push(rect.top());
    vertical.push(rect.center().y);
    vertical.push(rect.bottom());
}

/// What lies under the pointer when a press begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointerTarget {
    /// Whether no container lays the control out.
    pub movable: bool,
    /// Whether the pointer is on one of the control's handles.
    pub on_handle: bool,
    /// Whether that handle is an edge, corner or anchor rather than the body.
    pub on_edge: bool,
    /// Whether a descendant of the control lies above the pointer.
    pub over_descendant: bool,
}

/// Decides whether a press starts moving the control: it must be movable and
/// pressed on a handle, at its edge or with no descendant above it.
pub fn begins_drag(target: &PointerTarget) -> bool {
    if !target.movable || !target.on_handle {
        return false;
    }
    target.on_edge || !target.over_descendant
}
