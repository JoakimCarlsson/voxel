//! The contribution API of the engine subsystems the editor authors.
//!
//! A subsystem (camera, light, voxel, audio, animation, particles, interface)
//! plugs into the editor by registering contributions with the
//! [`SubsystemRegistry`] that lives in [`crate::app::state::EditorState`]. The
//! editor never names a subsystem outside [`register_builtin_subsystems`]; a
//! new subsystem is one folder under `subsystems/` with a `register` function
//! and one line there.
//!
//! # Contributions
//!
//! - [`InspectorContribution`]: the rows of one component type in the
//!   inspector. It returns `PropertyRow`s built with a
//!   [`RowContext`](crate::panels::property_table::RowContext), so a custom
//!   inspector is a few lines over the schema-driven rows; a component type
//!   with no contribution gets the generic schema rows.
//! - [`GizmoContribution`]: viewport gizmos of one component type, drawn into
//!   a [`GizmoSink`](crate::viewport::gizmo_draw::GizmoSink) with a
//!   [`GizmoScene`](crate::viewport::GizmoScene) to read the document from.
//! - A panel is a [`PanelEntry`], added with [`SubsystemRegistry::add_panel`]
//!   and installed into the panel registry when the editor starts.
//! - [`FrameContribution`]: work that runs every frame and hears of project
//!   and document changes.
//! - [`OverlayContribution`]: pointer input over the viewport, offered before
//!   the transform tools.
//!
//! # Registering
//!
//! ```ignore
//! pub fn register(registry: &mut SubsystemRegistry) {
//!     registry.add_inspector(Box::new(AudioSourceInspector));
//!     registry.add_gizmo(Rc::new(AudioSourceGizmo));
//! }
//! ```
//!
//! then add `audio::register(registry);` to [`register_builtin_subsystems`].

use std::rc::Rc;

use voxel_authoring::document::ComponentTarget;

use crate::app::context::EditorContext;
use crate::app::message::Message;
use crate::app::state::HostFacts;
use crate::panels::property_table::{PropertyRow, RowContext};
use crate::panels::registry::{PanelEntry, PanelRegistry};
use crate::subsystems;

pub use crate::viewport::GizmoContributor as GizmoContribution;

/// The facts of one frame given to frame contributions.
pub type FrameInfo = HostFacts;

/// Builds the inspector rows of one component type.
pub trait InspectorContribution {
    /// The component type key this contribution handles.
    fn component_type(&self) -> &str;

    /// The rows of one component, laid out in the section's property table.
    ///
    /// `cx` builds rows bound to the document (see
    /// [`RowContext`](crate::panels::property_table::RowContext)); rows
    /// edit through the document, so nothing here mutates state. Return
    /// [`RowContext::component_rows`] for the schema rows and add to them.
    fn inspect(&self, cx: &RowContext<'_>, target: ComponentTarget) -> Vec<PropertyRow<Message>>;
}

/// The pointer and modifier state of the viewport for one frame, given to
/// overlays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverlayInput {
    /// The pointer in window pixels.
    pub pointer: [f32; 2],
    /// Whether the pointer is over the viewport and free of the interface.
    pub hovered: bool,
    /// Whether the primary button went down this frame.
    pub pressed: bool,
    /// Whether the primary button is down.
    pub down: bool,
    /// Whether the primary button went up this frame.
    pub released: bool,
    /// Whether Escape was pressed this frame.
    pub cancel: bool,
    /// Whether Control is held.
    pub control: bool,
    /// Whether Shift is held.
    pub shift: bool,
    /// Whether Alt is held.
    pub alt: bool,
}

/// Handles pointer input over the viewport before the transform tools do.
pub trait OverlayContribution {
    /// Handles the viewport input of this frame; true when the overlay
    /// consumed it.
    fn update(&mut self, context: &mut EditorContext, input: &OverlayInput) -> bool;
}

/// Runs per-frame work for a subsystem and learns of project and document
/// changes.
pub trait FrameContribution {
    /// Runs once per frame.
    fn update(&mut self, context: &mut EditorContext, frame: &FrameInfo);

    /// Called after a different project has been opened; does nothing by
    /// default.
    fn project_changed(&mut self, _context: &mut EditorContext) {}

    /// Called after a document has been closed; does nothing by default.
    fn document_closed(&mut self, _context: &mut EditorContext) {}
}

/// Holds the contributions of every authored engine subsystem.
#[derive(Default)]
pub struct SubsystemRegistry {
    /// The inspector contributions.
    inspectors: Vec<Box<dyn InspectorContribution>>,
    /// The gizmo contributions, shared with the viewport.
    gizmos: Vec<Rc<dyn GizmoContribution>>,
    /// The panels subsystems add.
    panels: Vec<PanelEntry>,
    /// The frame contributions.
    frames: Vec<Box<dyn FrameContribution>>,
    /// The overlay contributions.
    overlays: Vec<Box<dyn OverlayContribution>>,
    /// The project revision frame contributions were last told about.
    seen_revision: u64,
}

impl SubsystemRegistry {
    /// Registers an inspector contribution; one registered earlier for the
    /// same component type is replaced.
    pub fn add_inspector(&mut self, contribution: Box<dyn InspectorContribution>) {
        self.inspectors
            .retain(|known| known.component_type() != contribution.component_type());
        self.inspectors.push(contribution);
    }

    /// Registers a gizmo contribution.
    pub fn add_gizmo(&mut self, contribution: Rc<dyn GizmoContribution>) {
        self.gizmos.push(contribution);
    }

    /// Registers a panel; a panel with the same id is replaced when the
    /// panels are installed.
    pub fn add_panel(&mut self, panel: PanelEntry) {
        self.panels.push(panel);
    }

    /// Registers a frame contribution.
    pub fn add_frame(&mut self, contribution: Box<dyn FrameContribution>) {
        self.frames.push(contribution);
    }

    /// Registers an overlay contribution.
    pub fn add_overlay(&mut self, contribution: Box<dyn OverlayContribution>) {
        self.overlays.push(contribution);
    }

    /// The inspector contribution for a component type.
    pub fn inspector(&self, kind: &str) -> Option<&dyn InspectorContribution> {
        self.inspectors
            .iter()
            .find(|contribution| contribution.component_type() == kind)
            .map(AsRef::as_ref)
    }

    /// The gizmo contributions, for the viewport to draw with.
    pub fn gizmos(&self) -> &[Rc<dyn GizmoContribution>] {
        &self.gizmos
    }

    /// Whether a gizmo contribution exists for a component type.
    pub fn has_gizmo(&self, kind: &str) -> bool {
        self.gizmos
            .iter()
            .any(|gizmo| gizmo.component_type() == kind)
    }

    /// The panels subsystems registered.
    pub fn panels(&self) -> &[PanelEntry] {
        &self.panels
    }

    /// Adds the registered panels to the panel registry.
    pub fn install_panels(&self, registry: &mut PanelRegistry) {
        for panel in &self.panels {
            registry.add(*panel);
        }
    }

    /// Runs every frame contribution; first tells them of a project opened
    /// since the last frame.
    pub fn update_frame(&mut self, context: &mut EditorContext, frame: &FrameInfo) {
        if context.project_revision != self.seen_revision {
            self.seen_revision = context.project_revision;
            self.project_changed(context);
        }
        for contribution in &mut self.frames {
            contribution.update(context, frame);
        }
    }

    /// Runs every overlay contribution; true when any consumed the input.
    pub fn update_overlays(&mut self, context: &mut EditorContext, input: &OverlayInput) -> bool {
        let mut used = false;
        for contribution in &mut self.overlays {
            used = contribution.update(context, input) || used;
        }
        used
    }

    /// Tells every frame contribution that a project was opened.
    pub fn project_changed(&mut self, context: &mut EditorContext) {
        for contribution in &mut self.frames {
            contribution.project_changed(context);
        }
    }

    /// Tells every frame contribution that a document was closed.
    pub fn document_closed(&mut self, context: &mut EditorContext) {
        for contribution in &mut self.frames {
            contribution.document_closed(context);
        }
    }
}

/// Registers the camera, light, voxel, audio, animation, particles and
/// interface subsystems.
///
/// A subsystem that is not listed yet adds its `register` call here.
pub fn register_builtin_subsystems(registry: &mut SubsystemRegistry) {
    subsystems::camera::register(registry);
    subsystems::light::register(registry);
    subsystems::voxel::register(registry);
    subsystems::audio::register(registry);
    subsystems::animation::inspector::register(registry);
    subsystems::ui::register(registry);
    subsystems::particles::register(registry);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An inspector contribution for one type, returning no rows.
    struct Empty(&'static str);

    impl InspectorContribution for Empty {
        /// The type this contribution is for.
        fn component_type(&self) -> &str {
            self.0
        }

        /// No rows.
        fn inspect(
            &self,
            _cx: &RowContext<'_>,
            _target: ComponentTarget,
        ) -> Vec<PropertyRow<Message>> {
            Vec::new()
        }
    }

    /// A frame contribution counting what it hears.
    struct Counting(Rc<std::cell::Cell<[u32; 3]>>);

    impl FrameContribution for Counting {
        /// Counts a frame.
        fn update(&mut self, _context: &mut EditorContext, _frame: &FrameInfo) {
            let mut counts = self.0.get();
            counts[0] += 1;
            self.0.set(counts);
        }

        /// Counts a project change.
        fn project_changed(&mut self, _context: &mut EditorContext) {
            let mut counts = self.0.get();
            counts[1] += 1;
            self.0.set(counts);
        }

        /// Counts a closed document.
        fn document_closed(&mut self, _context: &mut EditorContext) {
            let mut counts = self.0.get();
            counts[2] += 1;
            self.0.set(counts);
        }
    }

    /// An overlay that consumes input only while the pointer is hovering.
    struct Hover;

    impl OverlayContribution for Hover {
        /// Consumes the input of a hovering pointer.
        fn update(&mut self, _context: &mut EditorContext, input: &OverlayInput) -> bool {
            input.hovered
        }
    }

    /// Inspectors are found by type and a later one replaces an earlier one.
    #[test]
    fn inspectors_are_found_by_type() {
        let mut registry = SubsystemRegistry::default();
        registry.add_inspector(Box::new(Empty("a")));
        registry.add_inspector(Box::new(Empty("b")));
        registry.add_inspector(Box::new(Empty("a")));
        assert!(registry.inspector("a").is_some());
        assert!(registry.inspector("b").is_some());
        assert!(registry.inspector("c").is_none());
        assert_eq!(registry.inspectors.len(), 2);
    }

    /// Frame contributions hear frames, project changes and closed documents.
    #[test]
    fn frame_contributions_hear_everything() {
        let counts = Rc::new(std::cell::Cell::new([0; 3]));
        let mut registry = SubsystemRegistry::default();
        registry.add_frame(Box::new(Counting(counts.clone())));
        let mut context = EditorContext::default();
        registry.update_frame(&mut context, &FrameInfo::default());
        registry.update_frame(&mut context, &FrameInfo::default());
        registry.project_changed(&mut context);
        registry.document_closed(&mut context);
        assert_eq!(counts.get(), [2, 1, 1]);
    }

    /// Overlays report whether any consumed the input.
    #[test]
    fn overlays_report_consumption() {
        let mut registry = SubsystemRegistry::default();
        let mut context = EditorContext::default();
        assert!(!registry.update_overlays(&mut context, &OverlayInput::default()));
        registry.add_overlay(Box::new(Hover));
        let hovering = OverlayInput {
            hovered: true,
            ..OverlayInput::default()
        };
        assert!(registry.update_overlays(&mut context, &hovering));
        assert!(!registry.update_overlays(&mut context, &OverlayInput::default()));
    }

    /// Panels are installed into the panel registry once.
    #[test]
    fn panels_install_into_the_registry() {
        use crate::panels::registry::Slot;
        let mut registry = SubsystemRegistry::default();
        registry.add_panel(PanelEntry::new(
            "extra",
            "Extra",
            voxel_gui::icons::COMPONENT,
            Slot::Bottom,
            |state| crate::panels::placeholder(state, "Extra", "a subsystem panel"),
        ));
        let mut panels = PanelRegistry::builtin();
        registry.install_panels(&mut panels);
        registry.install_panels(&mut panels);
        assert!(panels.find("extra").is_some());
        assert_eq!(
            panels
                .entries()
                .iter()
                .filter(|entry| entry.id == "extra")
                .count(),
            1
        );
    }
}
