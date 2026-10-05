//! The animation panel: the timeline of an animation clip.
//!
//! The panel itself lives in [`crate::subsystems::animation`]; this module is
//! its place in the panel list.

use super::registry::View;
use crate::app::state::EditorState;

pub use crate::subsystems::animation::panel::Message;

/// Applies an animation message.
pub fn update(state: &mut EditorState, message: Message) {
    crate::subsystems::animation::panel::update(state, message);
}

/// Builds the animation panel.
pub fn view(state: &EditorState) -> View {
    crate::subsystems::animation::view::view(state)
}
