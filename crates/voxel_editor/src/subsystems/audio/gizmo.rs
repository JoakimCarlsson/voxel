//! The decisions behind the audio inspectors and gizmos: which tone and label
//! a component gets. Drawing is left to the viewport.

use voxel_math::Vec3;

/// The palette role a gizmo is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GizmoTone {
    /// Something is wrong.
    Error,
    /// Disabled or inert.
    Disabled,
    /// Selected.
    Accent,
    /// Not selected.
    Secondary,
    /// Worth attention.
    Warning,
}

/// What a source gizmo shows: selected, missing its resource, or muted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SourceState {
    /// Whether the entity is selected.
    pub selected: bool,
    /// Whether the source's resource is absent from the project.
    pub missing: bool,
    /// Whether the source's gain is zero or less.
    pub muted: bool,
}

/// Picks the tone of an audio source gizmo: error when missing, disabled when
/// the component is disabled or muted, otherwise accent when selected or
/// secondary.
pub fn source_tone(enabled: bool, state: SourceState) -> GizmoTone {
    if state.missing {
        return GizmoTone::Error;
    }
    if !enabled || state.muted {
        return GizmoTone::Disabled;
    }
    if state.selected {
        GizmoTone::Accent
    } else {
        GizmoTone::Secondary
    }
}

/// Returns the label a selected source shows, if any: missing, disabled or
/// muted, in that order.
pub fn source_label(enabled: bool, state: SourceState) -> Option<&'static str> {
    if !state.selected || !(state.muted || state.missing || !enabled) {
        return None;
    }
    Some(if state.missing {
        "missing"
    } else if !enabled {
        "disabled"
    } else {
        "muted"
    })
}

/// Picks the tone of a listener gizmo.
pub fn listener_tone(enabled: bool, selected: bool) -> GizmoTone {
    zone_tone(enabled, selected)
}

/// Tells whether a selected listener is labelled inactive: it is selected and
/// its `active` property is false.
pub fn listener_inactive_label(selected: bool, active: bool) -> bool {
    selected && !active
}

/// Picks the tone of a zone gizmo: disabled when the component is, else accent
/// when selected, else secondary.
pub fn zone_tone(enabled: bool, selected: bool) -> GizmoTone {
    if !enabled {
        GizmoTone::Disabled
    } else if selected {
        GizmoTone::Accent
    } else {
        GizmoTone::Secondary
    }
}

/// Returns the translucent floor fill of a selected zone: the colour's channels
/// with an alpha of 0x22, in the 0xAABBGGRR layout of the colour it derives
/// from.
pub fn zone_fill_color(color: u32) -> u32 {
    (color & 0x00FF_FFFF) | 0x2200_0000
}

/// Formats a zone's size in metres as the inspector shows it, for half extents.
pub fn zone_size_text(half: Vec3) -> String {
    format!(
        "{:.6} x {:.6} x {:.6} m",
        half.x * 2.0,
        half.y * 2.0,
        half.z * 2.0
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A missing resource outranks every other state.
    #[test]
    fn missing_source_is_an_error() {
        let state = SourceState {
            selected: true,
            missing: true,
            muted: true,
        };
        assert_eq!(source_tone(false, state), GizmoTone::Error);
        assert_eq!(source_label(false, state), Some("missing"));
    }

    /// Disabled and muted sources are grey and labelled only when selected.
    #[test]
    fn disabled_and_muted_sources() {
        let muted = SourceState {
            selected: true,
            muted: true,
            ..SourceState::default()
        };
        assert_eq!(source_tone(true, muted), GizmoTone::Disabled);
        assert_eq!(source_label(true, muted), Some("muted"));
        assert_eq!(source_label(false, muted), Some("disabled"));
        let unselected = SourceState {
            muted: true,
            ..SourceState::default()
        };
        assert_eq!(source_label(true, unselected), None);
        assert_eq!(
            source_tone(true, SourceState::default()),
            GizmoTone::Secondary
        );
    }

    /// Selection picks the accent for listeners and zones.
    #[test]
    fn zone_and_listener_tones() {
        assert_eq!(zone_tone(true, true), GizmoTone::Accent);
        assert_eq!(listener_tone(false, true), GizmoTone::Disabled);
        assert!(listener_inactive_label(true, false));
        assert!(!listener_inactive_label(false, false));
        assert_eq!(zone_fill_color(0xFF11_2233), 0x2211_2233);
    }

    /// The size reads in metres with six decimals, like `std::to_string`.
    #[test]
    fn size_text() {
        let text = zone_size_text(Vec3 {
            x: 2.0,
            y: 2.0,
            z: 0.5,
        });
        assert_eq!(text, "4.000000 x 4.000000 x 1.000000 m");
    }
}
