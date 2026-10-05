//! The animation subsystem of the editor: the headless logic of the clip
//! timeline, its key and marker editing, and the preview pose.

pub mod clip_edit;
pub mod inspector;
pub mod interaction;
pub mod panel;
pub mod pose;
pub mod preview;
pub mod state;
pub mod timeline;
pub mod view;

pub use clip_edit::{
    erase_key, erase_marker, find_key, find_marker, set_key, set_marker, sort_keys, sort_markers,
};
pub use preview::{PlayerCandidate, PoseStage, PosedTarget, apply_pose, player_node};
pub use state::{
    ClipRequest, HEADER_WIDTH, KEY_RADIUS, KeyRef, MINIMUM_VISIBLE_SECONDS, NodePose, ROW_HEIGHT,
    RULER_HEIGHT, TimelineState, Wheel, problems,
};
pub use timeline::{
    KeySlot, PlaybackState, SnapGrid, TimelineLane, advance_playhead, snap_seconds, tick_spacing,
};

#[cfg(test)]
mod tests;
