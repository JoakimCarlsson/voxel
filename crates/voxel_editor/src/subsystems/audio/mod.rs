//! The audio subsystem of the editor: the preview mixer, the `.audio` resource
//! editor and the decisions behind the audio inspectors and gizmos.

pub mod assets;
pub mod frame;
pub mod gizmo;
pub mod gizmos;
pub mod host;
pub mod inspector;
pub mod panel;
pub mod preview;
pub mod resource;

pub use frame::register;
pub use gizmo::{
    GizmoTone, SourceState, listener_inactive_label, listener_tone, source_label, source_tone,
    zone_fill_color, zone_size_text, zone_tone,
};
pub use host::{AudioAssets, Console, PreviewClip};
pub use preview::{AudioPreview, audio_preview, with_audio_preview};
pub use resource::{
    AudioResourceEditor, open_audio_resource, requested_audio_resource,
    take_requested_audio_resource,
};
