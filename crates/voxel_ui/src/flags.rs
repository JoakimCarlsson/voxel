//! The small enumerations that say how a control is placed, sized, picked and
//! focused. Each reads from the integer the C++ enumeration of the same name
//! has, and an unknown integer falls back to the default.

/// A side of a rectangle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    /// The left edge.
    Left,
    /// The top edge.
    Top,
    /// The right edge.
    Right,
    /// The bottom edge.
    Bottom,
}

impl Side {
    /// The side an integer names; the bottom for any other.
    pub fn from_index(index: usize) -> Self {
        match index {
            0 => Self::Left,
            1 => Self::Top,
            2 => Self::Right,
            _ => Self::Bottom,
        }
    }

    /// The position of the side among the four.
    pub fn index(self) -> usize {
        self as usize
    }
}

/// How a container sizes and places a child along one axis, as bits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SizeFlags(pub u8);

impl SizeFlags {
    /// Keeps the minimum size at the beginning of the room.
    pub const NONE: Self = Self(0);
    /// Fills the room.
    pub const FILL: Self = Self(1);
    /// Takes a share of the spare room.
    pub const EXPAND: Self = Self(2);
    /// Keeps the minimum size in the middle of the room.
    pub const SHRINK_CENTER: Self = Self(4);
    /// Keeps the minimum size at the end of the room.
    pub const SHRINK_END: Self = Self(8);

    /// Whether any bit of `flag` is set.
    pub fn has(self, flag: Self) -> bool {
        self.0 & flag.0 != 0
    }
}

/// Which way a control grows when its minimum size exceeds its rectangle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GrowDirection {
    /// Towards the beginning of the axis.
    Begin,
    /// Towards the end of the axis.
    End,
    /// Equally both ways.
    Both,
}

impl GrowDirection {
    /// The direction an integer names; the end for any other.
    pub fn from_index(index: u32) -> Self {
        match index {
            0 => Self::Begin,
            2 => Self::Both,
            _ => Self::End,
        }
    }
}

/// How a control takes part in pointer routing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MouseFilter {
    /// Takes the pointer and hides what is under it.
    Stop,
    /// Lets what is under it have the pointer too.
    Pass,
    /// Is not there for the pointer.
    Ignore,
}

impl MouseFilter {
    /// The filter an integer names; stop for any other.
    pub fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Pass,
            2 => Self::Ignore,
            _ => Self::Stop,
        }
    }
}

/// How a control can receive keyboard focus.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FocusMode {
    /// Never.
    None,
    /// By a click only.
    Click,
    /// By a click and by navigation.
    All,
}

impl FocusMode {
    /// The mode an integer names; none for any other.
    pub fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Click,
            2 => Self::All,
            _ => Self::None,
        }
    }
}

/// Where text sits across its room.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HorizontalAlignment {
    /// At the left.
    Left,
    /// In the middle.
    Center,
    /// At the right.
    Right,
}

impl HorizontalAlignment {
    /// The alignment an integer names; left for any other.
    pub fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Center,
            2 => Self::Right,
            _ => Self::Left,
        }
    }

    /// The offset that places `used` within `available`.
    pub fn offset(self, available: f32, used: f32) -> f32 {
        match self {
            Self::Left => 0.0,
            Self::Center => (available - used) * 0.5,
            Self::Right => available - used,
        }
    }
}

/// Where text sits down its room.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VerticalAlignment {
    /// At the top.
    Top,
    /// In the middle.
    Center,
    /// At the bottom.
    Bottom,
}

impl VerticalAlignment {
    /// The alignment an integer names; top for any other.
    pub fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Center,
            2 => Self::Bottom,
            _ => Self::Top,
        }
    }

    /// The offset that places `used` within `available`.
    pub fn offset(self, available: f32, used: f32) -> f32 {
        match self {
            Self::Top => 0.0,
            Self::Center => (available - used) * 0.5,
            Self::Bottom => available - used,
        }
    }
}

/// How a texture fits its control.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StretchMode {
    /// Stretched to fill.
    Scale,
    /// At its own size in the corner.
    Keep,
    /// At its own size in the middle.
    KeepCentered,
    /// As large as fits with its proportions, in the corner.
    KeepAspect,
    /// As large as fits with its proportions, in the middle.
    KeepAspectCentered,
    /// Repeated.
    Tile,
}

impl StretchMode {
    /// The mode an integer names; scale for any other.
    pub fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Keep,
            2 => Self::KeepCentered,
            3 => Self::KeepAspect,
            4 => Self::KeepAspectCentered,
            5 => Self::Tile,
            _ => Self::Scale,
        }
    }
}

/// Which way a progress bar fills.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FillMode {
    /// From the left.
    BeginToEnd,
    /// From the right.
    EndToBegin,
    /// From the top.
    TopToBottom,
    /// From the bottom.
    BottomToTop,
}

impl FillMode {
    /// The mode an integer names; left to right for any other.
    pub fn from_index(index: u32) -> Self {
        match index {
            1 => Self::EndToBegin,
            2 => Self::TopToBottom,
            3 => Self::BottomToTop,
            _ => Self::BeginToEnd,
        }
    }
}

/// The four anchors a layout preset sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PresetAnchors {
    /// The left anchor.
    pub left: f32,
    /// The top anchor.
    pub top: f32,
    /// The right anchor.
    pub right: f32,
    /// The bottom anchor.
    pub bottom: f32,
}

/// The anchors of the layout preset an integer names, in the order the C++
/// `LayoutPreset` lists them; the top left for any other.
pub fn preset_anchors(preset: u32) -> PresetAnchors {
    let (left, top, right, bottom) = match preset {
        1 => (1.0, 0.0, 1.0, 0.0),
        2 => (0.0, 1.0, 0.0, 1.0),
        3 => (1.0, 1.0, 1.0, 1.0),
        4 => (0.0, 0.5, 0.0, 0.5),
        5 => (0.5, 0.0, 0.5, 0.0),
        6 => (1.0, 0.5, 1.0, 0.5),
        7 => (0.5, 1.0, 0.5, 1.0),
        8 => (0.5, 0.5, 0.5, 0.5),
        9 => (0.0, 0.0, 0.0, 1.0),
        10 => (0.0, 0.0, 1.0, 0.0),
        11 => (1.0, 0.0, 1.0, 1.0),
        12 => (0.0, 1.0, 1.0, 1.0),
        13 => (0.0, 0.5, 1.0, 0.5),
        14 => (0.5, 0.0, 0.5, 1.0),
        15 => (0.0, 0.0, 1.0, 1.0),
        _ => (0.0, 0.0, 0.0, 0.0),
    };
    PresetAnchors {
        left,
        top,
        right,
        bottom,
    }
}
