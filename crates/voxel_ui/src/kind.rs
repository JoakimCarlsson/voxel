//! What a control is, and the state that belongs to its kind alone.

use voxel_slot::Handle;

use crate::flags::{
    FillMode, FocusMode, HorizontalAlignment, MouseFilter, StretchMode, VerticalAlignment,
};
use crate::geometry::Vec2;

/// A range of values with a step and a page.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeData {
    /// The least value.
    pub minimum: f64,
    /// The greatest value, counting the page.
    pub maximum: f64,
    /// The granularity of the value; none when zero.
    pub step: f64,
    /// The size of the visible page, which the value cannot reach the end of.
    pub page: f64,
    /// The value.
    pub value: f64,
}

impl Default for RangeData {
    /// Zero to a hundred in steps of a hundredth.
    fn default() -> Self {
        Self {
            minimum: 0.0,
            maximum: 100.0,
            step: 0.01,
            page: 0.0,
            value: 0.0,
        }
    }
}

/// The state every button has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ButtonBase {
    /// Whether the button ignores input.
    pub disabled: bool,
    /// Whether a press toggles the button rather than only pressing it.
    pub toggle: bool,
    /// Whether a toggle button is on.
    pub pressed: bool,
    /// Whether the button is held down.
    pub held: bool,
}

/// A push button.
#[derive(Clone, Debug, PartialEq)]
pub struct ButtonData {
    /// What every button has.
    pub base: ButtonBase,
    /// The label.
    pub text: Vec<u8>,
    /// The icon texture, or zero.
    pub icon: u64,
    /// The size the icon is drawn at.
    pub icon_size: Vec2,
    /// Where the label and icon sit.
    pub alignment: HorizontalAlignment,
}

/// A check box.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckData {
    /// What every button has.
    pub base: ButtonBase,
    /// The label.
    pub text: Vec<u8>,
}

/// A label.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelData {
    /// The text, in lines.
    pub text: Vec<u8>,
    /// Where each line sits across.
    pub horizontal: HorizontalAlignment,
    /// Where the lines sit down.
    pub vertical: VerticalAlignment,
}

/// A texture.
#[derive(Clone, Debug, PartialEq)]
pub struct TextureData {
    /// The texture, or zero.
    pub texture: u64,
    /// The size of the texture in pixels.
    pub texture_size: Vec2,
    /// How the texture fits.
    pub stretch: StretchMode,
    /// Whether it is mirrored across.
    pub flip_h: bool,
    /// Whether it is mirrored down.
    pub flip_v: bool,
}

/// A progress bar.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgressData {
    /// The range it shows.
    pub range: RangeData,
    /// Which way it fills.
    pub fill: FillMode,
    /// Whether it prints the percentage.
    pub show_percentage: bool,
}

/// A slider.
#[derive(Clone, Debug, PartialEq)]
pub struct SliderData {
    /// The range it sets.
    pub range: RangeData,
    /// Whether it runs up rather than across.
    pub vertical: bool,
    /// Whether the grabber is being dragged.
    pub grabbing: bool,
}

/// A scroll bar.
#[derive(Clone, Debug, PartialEq)]
pub struct ScrollBarData {
    /// The range it scrolls.
    pub range: RangeData,
    /// Whether it runs down rather than across.
    pub vertical: bool,
    /// Whether the grabber is being dragged.
    pub grabbing: bool,
    /// How far into the grabber the press was.
    pub grab_offset: f32,
}

/// A line of editable text.
#[derive(Clone, Debug, PartialEq)]
pub struct LineEditData {
    /// The text.
    pub text: Vec<u8>,
    /// What is shown while the text is empty.
    pub placeholder: Vec<u8>,
    /// Whether the text can be changed.
    pub editable: bool,
    /// Whether the text is shown as asterisks.
    pub secret: bool,
    /// The most bytes the text can hold; unlimited when zero.
    pub max_length: usize,
    /// The caret as a byte index.
    pub caret: usize,
    /// The other end of the selection as a byte index.
    pub selection_anchor: usize,
    /// Whether a selection is being made.
    pub selecting: bool,
    /// Whether the pointer is dragging a selection.
    pub dragging: bool,
    /// How far the text is scrolled to the left.
    pub scroll: f32,
}

/// How a box container is named for themes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoxFlavor {
    /// A box container of either direction.
    Plain,
    /// A column.
    Column,
    /// A row.
    Row,
}

/// A row or column container.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxData {
    /// Whether children run down rather than across.
    pub vertical: bool,
    /// Which theme type names it.
    pub flavor: BoxFlavor,
}

/// A scroll container.
#[derive(Clone, Debug, PartialEq)]
pub struct ScrollData {
    /// The horizontal bar, once the owner has made it.
    pub horizontal_bar: Option<Handle>,
    /// The vertical bar, once the owner has made it.
    pub vertical_bar: Option<Handle>,
    /// Whether it scrolls across.
    pub horizontal_enabled: bool,
    /// Whether it scrolls down.
    pub vertical_enabled: bool,
}

/// A tab container.
#[derive(Clone, Debug, PartialEq)]
pub struct TabsData {
    /// The title of each tab.
    pub titles: Vec<Vec<u8>>,
    /// The tab shown.
    pub current: usize,
}

/// A popup.
#[derive(Clone, Debug, PartialEq)]
pub struct PopupData {
    /// Whether it is open.
    pub open: bool,
    /// Whether a click outside closes it.
    pub close_on_outside_click: bool,
}

/// One row of a menu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuItem {
    /// The label.
    pub label: Vec<u8>,
    /// The shortcut shown at the end.
    pub shortcut: Vec<u8>,
    /// Whether the row is a rule.
    pub separator: bool,
    /// Whether the row cannot be chosen.
    pub disabled: bool,
    /// Whether the row is ticked.
    pub checked: bool,
    /// Whether the row can be ticked.
    pub checkable: bool,
}

/// A popup menu.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuData {
    /// The popup it is.
    pub popup: PopupData,
    /// The rows.
    pub items: Vec<MenuItem>,
    /// The row the pointer is over.
    pub hovered: Option<usize>,
}

/// What a control is and the state that belongs to it alone.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A bare control, such as the root, which draws nothing.
    Control,
    /// A rectangle with a background.
    Panel,
    /// Text.
    Label(LabelData),
    /// A texture.
    TextureRect(TextureData),
    /// A push button.
    Button(ButtonData),
    /// A check box.
    CheckBox(CheckData),
    /// A bar that shows progress.
    ProgressBar(ProgressData),
    /// A grabber on a track.
    Slider(SliderData),
    /// A bar that scrolls something.
    ScrollBar(ScrollBarData),
    /// A line of editable text.
    LineEdit(Box<LineEditData>),
    /// A row or a column of children.
    Box(BoxData),
    /// Children inset by the margin constants.
    Margin,
    /// Children centred at their minimum size.
    Center,
    /// Children inset by a panel's background, which it draws.
    PanelContainer,
    /// Children in rows of columns.
    Grid(u32),
    /// A window onto a larger child.
    Scroll(ScrollData),
    /// Children of which one is shown.
    Tabs(TabsData),
    /// A box shown above the interface, around its children.
    Popup(PopupData),
    /// A list of items shown above the interface.
    PopupMenu(MenuData),
}

/// The theme types of a kind, most specific first.
const CONTROL_TYPES: &[&str] = &["Control"];
/// The theme types of a panel.
const PANEL_TYPES: &[&str] = &["Panel", "Control"];
/// The theme types of a label.
const LABEL_TYPES: &[&str] = &["Label", "Control"];
/// The theme types of a texture rectangle.
const TEXTURE_TYPES: &[&str] = &["TextureRect", "Control"];
/// The theme types of a button.
const BUTTON_TYPES: &[&str] = &["Button", "BaseButton", "Control"];
/// The theme types of a check box.
const CHECK_TYPES: &[&str] = &["CheckBox", "BaseButton", "Control"];
/// The theme types of a progress bar.
const PROGRESS_TYPES: &[&str] = &["ProgressBar", "Range", "Control"];
/// The theme types of a slider.
const SLIDER_TYPES: &[&str] = &["Slider", "Range", "Control"];
/// The theme types of a scroll bar.
const SCROLL_BAR_TYPES: &[&str] = &["ScrollBar", "Range", "Control"];
/// The theme types of a line edit.
const LINE_EDIT_TYPES: &[&str] = &["LineEdit", "Control"];
/// The theme types of a plain box container.
const BOX_TYPES: &[&str] = &["BoxContainer", "Container", "Control"];
/// The theme types of a column.
const COLUMN_TYPES: &[&str] = &["VBoxContainer", "BoxContainer", "Container", "Control"];
/// The theme types of a row.
const ROW_TYPES: &[&str] = &["HBoxContainer", "BoxContainer", "Container", "Control"];
/// The theme types of a margin container.
const MARGIN_TYPES: &[&str] = &["MarginContainer", "Container", "Control"];
/// The theme types of a centre container.
const CENTER_TYPES: &[&str] = &["CenterContainer", "Container", "Control"];
/// The theme types of a panel container.
const PANEL_CONTAINER_TYPES: &[&str] = &["PanelContainer", "Container", "Control"];
/// The theme types of a grid container.
const GRID_TYPES: &[&str] = &["GridContainer", "Container", "Control"];
/// The theme types of a scroll container.
const SCROLL_TYPES: &[&str] = &["ScrollContainer", "Container", "Control"];
/// The theme types of a tab container.
const TABS_TYPES: &[&str] = &["TabContainer", "Container", "Control"];
/// The theme types of a popup.
const POPUP_TYPES: &[&str] = &["Popup", "Container", "Control"];
/// The theme types of a popup menu.
const MENU_TYPES: &[&str] = &["PopupMenu", "Popup", "Container", "Control"];

impl Kind {
    /// The theme types of the kind, most specific first.
    pub fn theme_types(&self) -> &'static [&'static str] {
        match self {
            Self::Control => CONTROL_TYPES,
            Self::Panel => PANEL_TYPES,
            Self::Label(_) => LABEL_TYPES,
            Self::TextureRect(_) => TEXTURE_TYPES,
            Self::Button(_) => BUTTON_TYPES,
            Self::CheckBox(_) => CHECK_TYPES,
            Self::ProgressBar(_) => PROGRESS_TYPES,
            Self::Slider(_) => SLIDER_TYPES,
            Self::ScrollBar(_) => SCROLL_BAR_TYPES,
            Self::LineEdit(_) => LINE_EDIT_TYPES,
            Self::Box(data) => match data.flavor {
                BoxFlavor::Plain => BOX_TYPES,
                BoxFlavor::Column => COLUMN_TYPES,
                BoxFlavor::Row => ROW_TYPES,
            },
            Self::Margin => MARGIN_TYPES,
            Self::Center => CENTER_TYPES,
            Self::PanelContainer => PANEL_CONTAINER_TYPES,
            Self::Grid(_) => GRID_TYPES,
            Self::Scroll(_) => SCROLL_TYPES,
            Self::Tabs(_) => TABS_TYPES,
            Self::Popup(_) => POPUP_TYPES,
            Self::PopupMenu(_) => MENU_TYPES,
        }
    }

    /// Whether the control places its children itself rather than by anchors.
    pub fn is_container(&self) -> bool {
        matches!(
            self,
            Self::Box(_)
                | Self::Margin
                | Self::Center
                | Self::PanelContainer
                | Self::Grid(_)
                | Self::Scroll(_)
                | Self::Tabs(_)
                | Self::Popup(_)
                | Self::PopupMenu(_)
        )
    }

    /// Whether the control is placed, drawn and hit outside its parent.
    pub fn is_top_level(&self) -> bool {
        matches!(self, Self::Popup(_) | Self::PopupMenu(_))
    }

    /// How a new control of the kind takes the pointer.
    pub fn mouse_filter(&self) -> MouseFilter {
        match self {
            Self::Label(_) | Self::TextureRect(_) | Self::ProgressBar(_) => MouseFilter::Ignore,
            Self::Box(_) | Self::Margin | Self::Center | Self::PanelContainer | Self::Grid(_) => {
                MouseFilter::Pass
            }
            _ => MouseFilter::Stop,
        }
    }

    /// How a new control of the kind takes keyboard focus.
    pub fn focus_mode(&self) -> FocusMode {
        match self {
            Self::Button(_) | Self::CheckBox(_) | Self::Slider(_) | Self::LineEdit(_) => {
                FocusMode::All
            }
            _ => FocusMode::None,
        }
    }

    /// Whether a new control of the kind clips what it draws.
    pub fn clips(&self) -> bool {
        matches!(self, Self::Scroll(_) | Self::LineEdit(_))
    }

    /// The popup state, for the kinds that are popups.
    pub fn popup(&self) -> Option<&PopupData> {
        match self {
            Self::Popup(data) => Some(data),
            Self::PopupMenu(data) => Some(&data.popup),
            _ => None,
        }
    }

    /// The popup state, for the kinds that are popups.
    pub fn popup_mut(&mut self) -> Option<&mut PopupData> {
        match self {
            Self::Popup(data) => Some(data),
            Self::PopupMenu(data) => Some(&mut data.popup),
            _ => None,
        }
    }

    /// The range, for the kinds that are ranges.
    pub fn range(&self) -> Option<&RangeData> {
        match self {
            Self::ProgressBar(data) => Some(&data.range),
            Self::Slider(data) => Some(&data.range),
            Self::ScrollBar(data) => Some(&data.range),
            _ => None,
        }
    }

    /// The range, for the kinds that are ranges.
    pub fn range_mut(&mut self) -> Option<&mut RangeData> {
        match self {
            Self::ProgressBar(data) => Some(&mut data.range),
            Self::Slider(data) => Some(&mut data.range),
            Self::ScrollBar(data) => Some(&mut data.range),
            _ => None,
        }
    }

    /// The button state, for the kinds that are buttons.
    pub fn button(&self) -> Option<&ButtonBase> {
        match self {
            Self::Button(data) => Some(&data.base),
            Self::CheckBox(data) => Some(&data.base),
            _ => None,
        }
    }

    /// The button state, for the kinds that are buttons.
    pub fn button_mut(&mut self) -> Option<&mut ButtonBase> {
        match self {
            Self::Button(data) => Some(&mut data.base),
            Self::CheckBox(data) => Some(&mut data.base),
            _ => None,
        }
    }
}

/// A new kind of control of the given kind code, with the state its C++
/// constructor gives it. `vertical` is read by the kinds that have a direction.
pub fn new_kind(code: u32, vertical: bool) -> Kind {
    match code {
        1 => Kind::Panel,
        2 => Kind::Label(LabelData {
            text: Vec::new(),
            horizontal: HorizontalAlignment::Left,
            vertical: VerticalAlignment::Top,
        }),
        3 => Kind::TextureRect(TextureData {
            texture: 0,
            texture_size: Vec2::default(),
            stretch: StretchMode::Scale,
            flip_h: false,
            flip_v: false,
        }),
        4 => Kind::Button(ButtonData {
            base: ButtonBase::default(),
            text: Vec::new(),
            icon: 0,
            icon_size: Vec2::default(),
            alignment: HorizontalAlignment::Center,
        }),
        5 => Kind::CheckBox(CheckData {
            base: ButtonBase {
                toggle: true,
                ..ButtonBase::default()
            },
            text: Vec::new(),
        }),
        6 => Kind::ProgressBar(ProgressData {
            range: RangeData {
                step: 1.0,
                ..RangeData::default()
            },
            fill: FillMode::BeginToEnd,
            show_percentage: true,
        }),
        7 => Kind::Slider(SliderData {
            range: RangeData {
                step: 1.0,
                ..RangeData::default()
            },
            vertical,
            grabbing: false,
        }),
        8 => Kind::ScrollBar(ScrollBarData {
            range: RangeData {
                step: 1.0,
                ..RangeData::default()
            },
            vertical,
            grabbing: false,
            grab_offset: 0.0,
        }),
        9 => Kind::LineEdit(Box::new(LineEditData {
            text: Vec::new(),
            placeholder: Vec::new(),
            editable: true,
            secret: false,
            max_length: 0,
            caret: 0,
            selection_anchor: 0,
            selecting: false,
            dragging: false,
            scroll: 0.0,
        })),
        10 => Kind::Box(BoxData {
            vertical,
            flavor: BoxFlavor::Plain,
        }),
        11 => Kind::Box(BoxData {
            vertical: true,
            flavor: BoxFlavor::Column,
        }),
        12 => Kind::Box(BoxData {
            vertical: false,
            flavor: BoxFlavor::Row,
        }),
        13 => Kind::Margin,
        14 => Kind::Center,
        15 => Kind::PanelContainer,
        16 => Kind::Grid(1),
        17 => Kind::Scroll(ScrollData {
            horizontal_bar: None,
            vertical_bar: None,
            horizontal_enabled: true,
            vertical_enabled: true,
        }),
        18 => Kind::Tabs(TabsData {
            titles: Vec::new(),
            current: 0,
        }),
        19 => Kind::Popup(PopupData {
            open: false,
            close_on_outside_click: true,
        }),
        20 => Kind::PopupMenu(MenuData {
            popup: PopupData {
                open: false,
                close_on_outside_click: true,
            },
            items: Vec::new(),
            hovered: None,
        }),
        _ => Kind::Control,
    }
}
