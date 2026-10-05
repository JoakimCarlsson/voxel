//! The viewport gizmos of the audio components: a source's marker, facing,
//! distance rings and cone, a listener's ears and orientation, and a zone's
//! box with its transition margin.

use voxel_authoring::document::nodes::node_global_transform;
use voxel_document::builtin_schema::{AUDIO_LISTENER, AUDIO_SOURCE, AUDIO_ZONE};
use voxel_document::{ComponentRecord, Guid};
use voxel_gui::Palette;
use voxel_math::{Aabb, Vec3};
use voxel_stage::props::{property_asset, property_bool, property_float, property_vec3};

use super::gizmo::{
    GizmoTone, SourceState, listener_inactive_label, listener_tone, source_label, source_tone,
    zone_tone,
};
use crate::viewport::GizmoScene;
use crate::viewport::gizmo_draw::{
    Color, GizmoCircle, GizmoCone, GizmoDraw, GizmoSegment, GizmoSink, GizmoStroke,
};
use crate::viewport::recorder::gizmo_color;

/// The half length of the sideways ticks of a source marker.
const SIDE_TICK: f32 = 0.25;
/// The length of a source's facing line.
const FACING: f32 = 0.45;
/// The radius of the ear ring of a listener.
const EAR_RADIUS: f32 = 0.18;
/// The length of a listener's forward arrow.
const LISTENER_FORWARD: f32 = 0.6;
/// The length of a listener's up line.
const LISTENER_UP: f32 = 0.35;
/// The radius of a marker when selected and when not.
const MARKER: (f32, f32) = (7.0, 5.0);
/// The alpha of the floor fill of a selected zone.
const FLOOR_ALPHA: u8 = 0x22;

/// The colour of a tone in a palette.
pub fn tone_color(palette: &Palette, tone: GizmoTone) -> Color {
    gizmo_color(match tone {
        GizmoTone::Error => palette.error,
        GizmoTone::Disabled => palette.text_disabled,
        GizmoTone::Accent => palette.accent,
        GizmoTone::Secondary => palette.text_secondary,
        GizmoTone::Warning => palette.warning,
    })
}

/// The stroke of a gizmo, heavier while selected.
fn stroke(color: Color, selected: bool) -> GizmoStroke {
    GizmoStroke {
        color,
        thickness: if selected { 1.5 } else { 1.0 },
    }
}

/// Draws an audio source.
pub struct SourceGizmo;

impl crate::viewport::GizmoContributor for SourceGizmo {
    /// The audio source key.
    fn component_type(&self) -> &str {
        AUDIO_SOURCE
    }

    /// Draws the marker, the facing, the distance rings and the cone, and labels
    /// a missing, disabled, muted or non-spatial source.
    fn draw(
        &self,
        draw: &GizmoDraw,
        sink: &mut dyn GizmoSink,
        scene: &mut GizmoScene<'_>,
        node: Guid,
        component: &ComponentRecord,
        selected: bool,
    ) {
        let global = node_global_transform(scene.content, node);
        let resource = property_asset(component, "resource");
        let missing =
            !resource.asset.valid() || scene.assets.index().path_for(resource.asset).is_empty();
        let state = SourceState {
            selected,
            missing,
            muted: property_float(component, "gain", 1.0) <= 0.0,
        };
        let palette = &scene.theme.palette;
        let color = tone_color(palette, source_tone(component.enabled, state));
        let line = stroke(color, selected);
        draw.marker(
            sink,
            global.origin,
            if selected { MARKER.0 } else { MARKER.1 },
            line,
        );
        if let Some(label) = source_label(component.enabled, state) {
            draw.label(sink, global.origin, color, label);
        }
        let forward = -global.basis.z;
        let side = global.basis.x * SIDE_TICK;
        draw.line(
            sink,
            &GizmoSegment {
                from: global.origin,
                to: global.origin + side,
            },
            line,
        );
        draw.line(
            sink,
            &GizmoSegment {
                from: global.origin - side,
                to: global.origin,
            },
            line,
        );
        draw.line(
            sink,
            &GizmoSegment {
                from: global.origin,
                to: global.origin + forward * FACING,
            },
            line,
        );
        if !property_bool(component, "spatial", true) {
            if selected {
                draw.label(sink, global.origin, color, "2D");
            }
            return;
        }
        let minimum = property_float(component, "minimum_distance", 1.0);
        let maximum = property_float(component, "maximum_distance", 100.0);
        for radius in [minimum, maximum] {
            let ring = GizmoStroke {
                color,
                thickness: if radius == minimum {
                    line.thickness
                } else {
                    1.0
                },
            };
            for normal in [
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ] {
                draw.circle(
                    sink,
                    &GizmoCircle {
                        center: global.origin,
                        normal,
                        radius,
                    },
                    ring,
                );
            }
        }
        let outer = property_float(component, "cone_outer_degrees", 360.0);
        if outer < 360.0 {
            let inner = property_float(component, "cone_inner_degrees", 360.0);
            for (angle, tint) in [(inner, color), (outer, gizmo_color(palette.text_disabled))] {
                draw.cone(
                    sink,
                    &GizmoCone {
                        apex: global.origin,
                        direction: forward,
                        angle_degrees: angle * 0.5,
                        range: minimum,
                    },
                    tint,
                );
            }
        }
    }
}

/// Draws an audio listener.
pub struct ListenerGizmo;

impl crate::viewport::GizmoContributor for ListenerGizmo {
    /// The audio listener key.
    fn component_type(&self) -> &str {
        AUDIO_LISTENER
    }

    /// Draws the marker, the ear ring, the forward arrow and the up line, and
    /// labels an inactive listener while selected.
    fn draw(
        &self,
        draw: &GizmoDraw,
        sink: &mut dyn GizmoSink,
        scene: &mut GizmoScene<'_>,
        node: Guid,
        component: &ComponentRecord,
        selected: bool,
    ) {
        let global = node_global_transform(scene.content, node);
        let palette = &scene.theme.palette;
        let color = tone_color(palette, listener_tone(component.enabled, selected));
        let line = stroke(color, selected);
        draw.marker(
            sink,
            global.origin,
            if selected { MARKER.0 } else { MARKER.1 },
            line,
        );
        draw.circle(
            sink,
            &GizmoCircle {
                center: global.origin,
                normal: global.basis.x,
                radius: EAR_RADIUS,
            },
            line,
        );
        draw.arrow(
            sink,
            &GizmoSegment {
                from: global.origin,
                to: global.origin - global.basis.z * LISTENER_FORWARD,
            },
            line,
        );
        draw.line(
            sink,
            &GizmoSegment {
                from: global.origin,
                to: global.origin + global.basis.y * LISTENER_UP,
            },
            line,
        );
        if listener_inactive_label(selected, property_bool(component, "active", true)) {
            draw.label(
                sink,
                global.origin,
                gizmo_color(palette.warning),
                "inactive",
            );
        }
    }
}

/// Draws an audio zone.
pub struct ZoneGizmo;

impl crate::viewport::GizmoContributor for ZoneGizmo {
    /// The audio zone key.
    fn component_type(&self) -> &str {
        AUDIO_ZONE
    }

    /// Draws the zone box, the outer transition box and, while selected, a
    /// translucent floor.
    fn draw(
        &self,
        draw: &GizmoDraw,
        sink: &mut dyn GizmoSink,
        scene: &mut GizmoScene<'_>,
        node: Guid,
        component: &ComponentRecord,
        selected: bool,
    ) {
        let global = node_global_transform(scene.content, node);
        let half = property_vec3(component, "half_extents", Vec3::new(2.0, 2.0, 2.0));
        let palette = &scene.theme.palette;
        let color = tone_color(palette, zone_tone(component.enabled, selected));
        draw.draw_box(
            sink,
            &global,
            &Aabb::new(-half, half),
            stroke(color, selected),
        );
        let blend = property_float(component, "transition_distance", 1.0);
        let outer = Vec3::new(half.x + blend, half.y + blend, half.z + blend);
        draw.draw_box(
            sink,
            &global,
            &Aabb::new(-outer, outer),
            GizmoStroke {
                color: gizmo_color(palette.text_disabled),
                thickness: 1.0,
            },
        );
        if !selected {
            return;
        }
        let corners = [
            Vec3::new(-half.x, -half.y, -half.z),
            Vec3::new(half.x, -half.y, -half.z),
            Vec3::new(half.x, -half.y, half.z),
            Vec3::new(-half.x, -half.y, half.z),
        ];
        let projected: Vec<[f32; 2]> = corners
            .iter()
            .filter_map(|corner| draw.project(global.origin + global.basis * *corner))
            .collect();
        if projected.len() == corners.len() {
            let fill = color.with_alpha(FLOOR_ALPHA);
            sink.triangle_filled(projected[0], projected[1], projected[2], fill);
            sink.triangle_filled(projected[0], projected[2], projected[3], fill);
        }
    }
}
