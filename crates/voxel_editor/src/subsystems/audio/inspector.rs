//! The audio inspectors: the schema rows of the source, listener and zone
//! components, with the source's preview controls and the zone's size.

use voxel_authoring::document::ComponentTarget;
use voxel_document::builtin_schema::{AUDIO_LISTENER, AUDIO_SOURCE, AUDIO_ZONE};
use voxel_gui::{Interactive, Styled, button, checkbox, h_flex};
use voxel_math::Vec3;
use voxel_stage::props::{property_asset, property_vec3};

use super::gizmo::zone_size_text;
use super::panel::{Message as PanelMessage, wrap};
use super::preview::with_audio_preview;
use crate::app::message::Message;
use crate::app::subsystem::InspectorContribution;
use crate::panels::property_table::{PropertyRow, RowContext};

/// The label of an asset path, or `none`.
fn asset_text(path: &str) -> &str {
    if path.is_empty() { "none" } else { path }
}

/// Inspector for audio sources, with preview controls.
pub struct SourceInspector;

impl InspectorContribution for SourceInspector {
    /// The audio source key.
    fn component_type(&self) -> &str {
        AUDIO_SOURCE
    }

    /// The schema rows, the resolved asset path and the preview, stop and mute
    /// controls.
    fn inspect(&self, cx: &RowContext<'_>, target: ComponentTarget) -> Vec<PropertyRow<Message>> {
        let mut rows = cx.component_rows(target);
        let resource = cx
            .component(&target)
            .map(|component| property_asset(component, "resource"))
            .unwrap_or_default();
        rows.push(cx.readonly("Asset", asset_text(&resource.last_known_path)));
        let (playing, muted) = with_audio_preview(|preview| (preview.playing(), preview.muted()));
        let has_resource = resource.asset.valid();
        let reference = resource.clone();
        rows.push(
            cx.row(
                "Preview",
                h_flex()
                    .items_center()
                    .gap(6.0)
                    .child(
                        button("Preview")
                            .disabled(!has_resource)
                            .on_click(wrap(PanelMessage::PreviewReference(reference))),
                    )
                    .child(
                        button("Stop")
                            .disabled(!playing)
                            .on_click(wrap(PanelMessage::Stop)),
                    )
                    .child(
                        checkbox("Mute preview", muted)
                            .on_toggle(|muted| wrap(PanelMessage::Mute(muted))),
                    ),
            ),
        );
        rows
    }
}

/// Inspector for audio listeners.
pub struct ListenerInspector;

impl InspectorContribution for ListenerInspector {
    /// The audio listener key.
    fn component_type(&self) -> &str {
        AUDIO_LISTENER
    }

    /// The schema rows.
    fn inspect(&self, cx: &RowContext<'_>, target: ComponentTarget) -> Vec<PropertyRow<Message>> {
        cx.component_rows(target)
    }
}

/// Inspector for audio zones, with the size in metres.
pub struct ZoneInspector;

impl InspectorContribution for ZoneInspector {
    /// The audio zone key.
    fn component_type(&self) -> &str {
        AUDIO_ZONE
    }

    /// The schema rows and the size of the zone.
    fn inspect(&self, cx: &RowContext<'_>, target: ComponentTarget) -> Vec<PropertyRow<Message>> {
        let mut rows = cx.component_rows(target);
        let half = cx
            .component(&target)
            .map_or(Vec3::new(2.0, 2.0, 2.0), |component| {
                property_vec3(component, "half_extents", Vec3::new(2.0, 2.0, 2.0))
            });
        rows.push(cx.readonly("Size", &zone_size_text(half)));
        rows
    }
}
