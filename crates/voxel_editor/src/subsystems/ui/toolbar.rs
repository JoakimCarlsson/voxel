//! The floating toolbar of the canvas overlay: ruler, grid and snap switches,
//! the widget and preset menus and the guide reset, and the thread-wide state
//! that connects the overlay's frame to it.

use std::any::Any;
use std::cell::RefCell;

use voxel_document::builtin_schema::USER_INTERFACE_CATEGORY;
use voxel_gui::{
    Bounds, DragHandle, FocusId, Gesture, Interactive, Placement, Popup, Side, Styled, ValueRange,
    bounds_cell, button, checkbox, drag_state, drag_value, h_flex, measured, text, v_flex,
};

use super::layout::preset_choices;
use super::overlay::{CanvasFrame, CanvasInfo, UiCanvas};
use crate::app::actions::EditorAction;
use crate::app::message::Message as AppMessage;
use crate::app::state::EditorState;
use crate::panels::Custom;
use crate::panels::registry::View;

/// The id the toolbar's messages are addressed to.
pub const PANEL: &str = "ui_canvas";
/// The width of the grid step field.
const STEP_WIDTH: f32 = 56.0;
/// The opacity of the toolbar's background.
const ALPHA: f32 = 0.85;
/// The smallest and largest grid step.
const STEP_RANGE: (f64, f64) = (1.0, 512.0);

/// Which menu of the toolbar is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// The list of widgets to add.
    Widgets,
    /// The list of layout presets.
    Presets,
}

/// A message of the toolbar.
#[derive(Clone, Debug)]
pub enum Message {
    /// Shows or hides the rulers.
    Rulers(bool),
    /// Shows or hides the grid.
    Grid(bool),
    /// Turns snapping on or off.
    Snap(bool),
    /// An edit of the grid step.
    Step(Gesture<f64>),
    /// Opens a menu, or closes the open one.
    Menu(Option<Menu>),
    /// Adds a widget of a component type.
    AddWidget(String),
    /// Applies the preset at an index of the preset list.
    Preset(usize),
    /// Removes the guides of the open document.
    ClearGuides,
    /// Opens the interface the selected instance came from.
    OpenInterface(String),
}

/// What the toolbar keeps between frames.
struct Shared {
    /// The menu open, if any.
    menu: Option<Menu>,
    /// The state of the grid step field.
    step: DragHandle,
    /// Where the Add Widget button was painted.
    widgets: Bounds,
    /// Where the Preset button was painted.
    presets: Bounds,
    /// What the overlay reported last frame.
    info: CanvasInfo,
    /// The overlay.
    canvas: UiCanvas,
}

thread_local! {
    /// The toolbar's state; the editor is single threaded.
    static SHARED: RefCell<Shared> = RefCell::new(Shared {
        menu: None,
        step: drag_state(),
        widgets: bounds_cell(),
        presets: bounds_cell(),
        info: CanvasInfo::default(),
        canvas: UiCanvas::new(),
    });
}

/// Runs an action on the overlay.
pub fn with_canvas<T>(action: impl FnOnce(&mut UiCanvas) -> T) -> T {
    SHARED.with(|shared| action(&mut shared.borrow_mut().canvas))
}

/// Remembers what the overlay produced, for the toolbar to show.
pub fn note_frame(frame: &CanvasFrame) {
    SHARED.with(|shared| shared.borrow_mut().info = frame.info.clone());
}

/// Wraps a toolbar message for the application.
fn wrap(message: Message) -> AppMessage {
    Custom::message(PANEL, message)
}

/// Applies a toolbar message.
pub fn update(state: &mut EditorState, payload: &dyn Any) {
    let Some(message) = payload.downcast_ref::<Message>() else {
        return;
    };
    let context = &mut state.context;
    match message {
        Message::Rulers(shown) => context.settings.ui_rulers = *shown,
        Message::Grid(shown) => context.settings.ui_grid = *shown,
        Message::Snap(snap) => context.settings.ui_snap = *snap,
        Message::Step(Gesture::Changed(value)) => {
            context.settings.ui_grid_step = value.clamp(STEP_RANGE.0, STEP_RANGE.1) as f32;
        }
        Message::Step(_) => {}
        Message::Menu(menu) => SHARED.with(|shared| {
            let mut shared = shared.borrow_mut();
            shared.menu = if shared.menu == *menu { None } else { *menu };
        }),
        Message::AddWidget(kind) => {
            close_menu();
            context
                .actions
                .request(EditorAction::AddEntity, kind.clone());
        }
        Message::Preset(index) => {
            close_menu();
            let info = SHARED.with(|shared| shared.borrow().info.clone());
            if let Some(choice) = preset_choices().get(*index) {
                UiCanvas::apply_preset(context, &info.selected, choice);
            }
        }
        Message::ClearGuides => {
            let document = context
                .documents
                .current()
                .map(|document| document.path().to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            context
                .project_state
                .guides
                .retain(|guide| guide.document != document);
        }
        Message::OpenInterface(path) => {
            context
                .actions
                .request(EditorAction::OpenDocument, path.clone());
        }
    }
}

/// Closes the open menu.
fn close_menu() {
    SHARED.with(|shared| shared.borrow_mut().menu = None);
}

/// A flat entry of a menu.
fn entry(label: &str, message: Message) -> impl voxel_gui::Element<AppMessage> + use<> {
    button(label.to_owned()).flat().on_click(wrap(message))
}

/// The menu of widgets, one entry per interface component type.
fn widget_entries(state: &EditorState) -> voxel_gui::Div<AppMessage> {
    let mut column = v_flex().gap(1.0);
    for schema in state.context.registry.types() {
        if schema.category == USER_INTERFACE_CATEGORY {
            column = column.child(entry(&schema.label, Message::AddWidget(schema.key.clone())));
        }
    }
    column
}

/// The menu of layout presets.
fn preset_entries() -> voxel_gui::Div<AppMessage> {
    let mut column = v_flex().gap(1.0);
    for (index, choice) in preset_choices().iter().enumerate() {
        column = column.child(entry(choice.label, Message::Preset(index)));
    }
    column
}

/// The toolbar, or nothing while the overlay is not active.
pub fn view(state: &EditorState) -> Option<View> {
    let (info, menu, step, widgets, presets) = SHARED.with(|shared| {
        let shared = shared.borrow();
        (
            shared.info.clone(),
            shared.menu,
            shared.step.clone(),
            shared.widgets.clone(),
            shared.presets.clone(),
        )
    });
    if !info.active {
        return None;
    }
    let theme = &state.theme;
    let palette = theme.palette;
    let settings = &state.context.settings;
    let menu_popup = |kind: Menu, anchor: &Bounds, body: voxel_gui::Div<AppMessage>| {
        let open = menu == Some(kind);
        open.then(|| {
            Popup::new(
                Placement::Beside(anchor.get(), Side::Above),
                body.p(4.0)
                    .rounded(theme.metrics.radius)
                    .bg(palette.panel_background)
                    .border(theme.metrics.border, palette.border),
            )
            .on_dismiss(wrap(Message::Menu(None)))
        })
    };
    let mut column = v_flex()
        .gap(4.0)
        .p(6.0)
        .rounded(theme.metrics.radius)
        .bg(palette.panel_background.alpha(ALPHA))
        .border(theme.metrics.border, palette.border)
        .block_pointer();
    if let Some(path) = &info.instance_path {
        column = column.child(text("Instanced interface: open it to edit").secondary());
        if !path.is_empty() {
            column = column.child(
                button("Open Interface").on_click(wrap(Message::OpenInterface(path.clone()))),
            );
        }
    }
    let switches = h_flex()
        .items_center()
        .gap(8.0)
        .child(checkbox("Rulers", settings.ui_rulers).on_toggle(|on| wrap(Message::Rulers(on))))
        .child(checkbox("Grid", settings.ui_grid).on_toggle(|on| wrap(Message::Grid(on))))
        .child(
            drag_value(
                FocusId::named("ui_canvas.step"),
                step,
                f64::from(settings.ui_grid_step),
            )
            .speed(1.0)
            .range(ValueRange::between(STEP_RANGE.0, STEP_RANGE.1))
            .integer()
            .on_gesture(|gesture| wrap(Message::Step(gesture)))
            .w(STEP_WIDTH),
        )
        .child(checkbox("Snap", settings.ui_snap).on_toggle(|on| wrap(Message::Snap(on))));
    let actions = h_flex()
        .items_center()
        .gap(6.0)
        .child(measured(
            widgets.clone(),
            button("Add Widget").on_click(wrap(Message::Menu(Some(Menu::Widgets)))),
        ))
        .child(measured(
            presets.clone(),
            button("Preset")
                .disabled(!info.editable)
                .on_click(wrap(Message::Menu(Some(Menu::Presets)))),
        ))
        .child(
            button("Clear Guides")
                .disabled(!info.any_guide)
                .on_click(wrap(Message::ClearGuides)),
        );
    column = column
        .child(switches)
        .child(actions)
        .maybe_child(menu_popup(Menu::Widgets, &widgets, widget_entries(state)))
        .maybe_child(menu_popup(Menu::Presets, &presets, preset_entries()));
    if info.editable && !info.movable {
        column = column
            .child(text("Laid out by its container: set the container's properties").disabled());
    }
    Some(Box::new(column))
}

/// Registers the toolbar's message handler with the subsystem registry as a
/// panel that is never listed.
pub fn register(registry: &mut crate::app::subsystem::SubsystemRegistry) {
    use crate::panels::registry::{PanelEntry, Slot};
    registry.add_panel(
        PanelEntry::new(
            PANEL,
            "Interface Canvas",
            voxel_gui::icons::COMPONENT,
            Slot::Bottom,
            |_| Box::new(voxel_gui::div()),
        )
        .with_update(update)
        .with_visibility(|_| false, |_, _| {})
        .unlisted(),
    );
}
