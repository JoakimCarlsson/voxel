//! The panels of the editor.
//!
//! Each built-in panel is a module with a `view(&EditorState)` that builds its
//! elements, a `Message` of its own, and an `update(&mut EditorState, Message)`.
//! A panel declares itself with a [`registry::PanelEntry`].

use std::any::Any;
use std::rc::Rc;

use voxel_gui::{Styled, div, icons, text, v_flex};

use crate::app::message::Message as AppMessage;
use crate::app::state::EditorState;

pub mod animation;
pub mod console;
pub mod hierarchy;
pub mod hierarchy_logic;
mod hierarchy_menu;
mod hierarchy_state;
pub mod inspector;
mod inspector_settings;
pub mod inspector_state;
pub mod open_request;
pub mod payload;
pub mod profiler;
mod profiler_graph;
pub mod profiler_model;
mod profiler_tables;
pub mod project;
pub mod project_logic;
pub mod property_table;
pub mod property_table_edit;
pub mod registry;
pub mod search;

use registry::{PanelEntry, Slot, View};

/// A message of a panel, nested by panel so panels do not share an enum.
#[derive(Clone)]
pub enum Message {
    /// A message of the hierarchy.
    Hierarchy(hierarchy::Message),
    /// A message of the project panel.
    Project(project::Message),
    /// A message of the inspector.
    Inspector(inspector::Message),
    /// A message of the console.
    Console(console::Message),
    /// A message of the profiler.
    Profiler(profiler::Message),
    /// A message of the animation panel.
    Animation(animation::Message),
    /// A payload a panel registered later sends to itself.
    Custom(Custom),
}

/// A message to a panel that is not built in: the panel's id and a payload only
/// that panel knows how to read.
#[derive(Clone)]
pub struct Custom {
    /// The id of the panel the payload is for.
    pub panel: &'static str,
    /// The payload.
    pub payload: Rc<dyn Any>,
}

impl Custom {
    /// The message that delivers a payload to a panel.
    pub fn message<T: Any>(panel: &'static str, payload: T) -> AppMessage {
        AppMessage::Panel(Message::Custom(Self {
            panel,
            payload: Rc::new(payload),
        }))
    }
}

/// Applies a panel message to the editor state.
pub fn update(state: &mut EditorState, message: Message, registry: &registry::PanelRegistry) {
    match message {
        Message::Hierarchy(message) => hierarchy::update(state, message),
        Message::Project(message) => project::update(state, message),
        Message::Inspector(message) => inspector::update(state, message),
        Message::Console(message) => console::update(state, message),
        Message::Profiler(message) => profiler::update(state, message),
        Message::Animation(message) => animation::update(state, message),
        Message::Custom(custom) => {
            let handler = registry.find(custom.panel).and_then(|entry| entry.update);
            if let Some(handler) = handler {
                handler(state, custom.payload.as_ref());
            }
        }
    }
}

/// The built-in panels in the order the View menu lists them.
pub fn builtin_panels() -> Vec<PanelEntry> {
    vec![
        PanelEntry::new(
            "hierarchy",
            "Hierarchy",
            icons::ENTITY,
            Slot::Left,
            hierarchy::view,
        )
        .with_visibility(
            |settings| settings.show_hierarchy,
            |settings, shown| settings.show_hierarchy = shown,
        ),
        PanelEntry::new(
            "project",
            "Project",
            icons::FOLDER,
            Slot::Left,
            project::view,
        )
        .with_visibility(
            |settings| settings.show_assets,
            |settings, shown| settings.show_assets = shown,
        ),
        PanelEntry::new(
            "inspector",
            "Inspector",
            icons::COMPONENT,
            Slot::Right,
            inspector::view,
        )
        .with_visibility(
            |settings| settings.show_inspector,
            |settings, shown| settings.show_inspector = shown,
        ),
        PanelEntry::new(
            "console",
            "Console",
            icons::SCRIPT,
            Slot::Bottom,
            console::view,
        )
        .with_visibility(
            |settings| settings.show_console,
            |settings, shown| settings.show_console = shown,
        ),
        PanelEntry::new(
            "profiler",
            "Profiler",
            icons::GRID,
            Slot::Bottom,
            profiler::view,
        )
        .with_visibility(
            |settings| settings.show_profiler,
            |settings, shown| settings.show_profiler = shown,
        ),
        PanelEntry::new(
            "animation",
            "Animation",
            icons::SCENE,
            Slot::Bottom,
            animation::view,
        )
        .hidden_at_first(),
    ]
}

/// The body of a panel that is not written yet: its name and what it will hold.
pub fn placeholder(state: &EditorState, title: &str, will_hold: &str) -> View {
    let palette = state.theme.palette;
    Box::new(
        v_flex()
            .p(8.0)
            .gap(4.0)
            .child(text(title.to_owned()).large())
            .child(text(format!("Placeholder: {will_hold}")).secondary())
            .child(div().h(1.0).bg(palette.border)),
    )
}
