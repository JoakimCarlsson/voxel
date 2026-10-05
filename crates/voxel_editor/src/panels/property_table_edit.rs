//! Edits made through property rows: how a gesture on a widget becomes live
//! previews of the document and one undo entry.
//!
//! A widget reports a [`Step`]: `Started` when a drag begins, `Changed` for
//! each value, `Ended` when the gesture finishes. The [`EditTracker`] remembers
//! the record as it was when the gesture began. While a gesture is open every
//! change is shown with `Document::preview_entity` or `preview_instance`
//! (no history); `Ended { committed: true }` then applies one `SetEntity` or
//! `SetInstance` command from the remembered record to the previewed one, and
//! `Ended { committed: false }` restores the remembered record. A `Changed`
//! with no gesture open (a typed number, a chosen option) is a complete edit
//! of its own and becomes one undo entry at once.
//!
//! What a change does to a record is a value: [`EntityChange`] and
//! [`InstanceChange`] carry the new value, so a message can be cloned,
//! compared and tested without the document.

use voxel_authoring::document::{Command, Document, DocumentChange};
use voxel_document::{
    ComponentRecord, EntityRecord, Guid, PrefabInstanceRecord, PropertyEntry, PropertyOverride,
    PropertyValue,
};
use voxel_gui::Gesture;
use voxel_math::{Basis, Quat, Vec3};

/// One step of the user changing a value. `Streamed` is a change of a text
/// field, which opens the gesture itself when none is open and is closed by a
/// following `Ended`.
#[derive(Clone, Debug, PartialEq)]
pub enum Step<T> {
    /// A drag began.
    Started,
    /// The value is now this; complete on its own outside a gesture.
    Changed(T),
    /// The value is now this, as part of a gesture that may not have started.
    Streamed(T),
    /// The gesture finished; `committed` is false when it was abandoned.
    Ended {
        /// Whether the edit stands.
        committed: bool,
    },
}

impl<T> Step<T> {
    /// The same step with its value mapped.
    pub fn map<U>(self, convert: impl FnOnce(T) -> U) -> Step<U> {
        match self {
            Self::Started => Step::Started,
            Self::Changed(value) => Step::Changed(convert(value)),
            Self::Streamed(value) => Step::Streamed(convert(value)),
            Self::Ended { committed } => Step::Ended { committed },
        }
    }
}

impl<T> From<Gesture<T>> for Step<T> {
    /// The step a widget gesture stands for.
    fn from(gesture: Gesture<T>) -> Self {
        match gesture {
            Gesture::Started => Self::Started,
            Gesture::Changed(value) => Self::Changed(value),
            Gesture::Ended { committed } => Self::Ended { committed },
        }
    }
}

/// Identifies one widget on one node for the duration of a gesture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditKey {
    /// The node edited.
    pub node: Guid,
    /// A hash naming the widget on the node.
    pub widget: u64,
}

impl EditKey {
    /// The key of the widget named `name` on `node`.
    pub fn new(node: Guid, name: &str) -> Self {
        Self {
            node,
            widget: voxel_gui::FocusId::named(name).0,
        }
    }
}

/// Remembers a node from before a gesture began, so one undo entry covers the
/// whole gesture.
#[derive(Clone, Debug, Default)]
pub struct EditTracker {
    /// The widget being tracked.
    key: Option<EditKey>,
    /// The entity as it was when the gesture began.
    entity_before: Option<EntityRecord>,
    /// The instance as it was when the gesture began.
    instance_before: Option<PrefabInstanceRecord>,
}

impl EditTracker {
    /// Whether a gesture is tracked for `key`.
    pub fn active(&self, key: EditKey) -> bool {
        self.key == Some(key)
    }

    /// Whether any gesture is tracked.
    pub const fn busy(&self) -> bool {
        self.key.is_some()
    }

    /// Forgets the gesture.
    pub fn clear(&mut self) {
        self.key = None;
        self.entity_before = None;
        self.instance_before = None;
    }
}

/// A change to an entity record.
#[derive(Clone, Debug, PartialEq)]
pub enum EntityChange {
    /// Renames the entity.
    Name(String),
    /// Activates or deactivates the entity.
    Active(bool),
    /// Moves the entity.
    Position(Vec3),
    /// Rotates the entity to Euler angles in degrees.
    Rotation(Vec3),
    /// Sets a property of a component.
    Property {
        /// The component.
        component: Guid,
        /// The property key.
        key: String,
        /// The new value.
        value: Box<PropertyValue>,
    },
}

/// A change to a prefab instance record.
#[derive(Clone, Debug, PartialEq)]
pub enum InstanceChange {
    /// Renames the instance.
    Name(String),
    /// Activates or deactivates the instance.
    Active(bool),
    /// Moves the instance.
    Position(Vec3),
    /// Rotates the instance to Euler angles in degrees.
    Rotation(Vec3),
    /// Sets an override of a property of a prefab component.
    Override {
        /// The prefab entity.
        entity: Guid,
        /// The prefab component.
        component: Guid,
        /// The property key.
        key: String,
        /// The overriding value.
        value: Box<PropertyValue>,
    },
}

/// The pitch, yaw and roll of a basis in degrees, as the inspector shows a
/// rotation.
pub fn euler_degrees(basis: &Basis) -> Vec3 {
    let pitch = (-basis.x.z).clamp(-1.0, 1.0).asin();
    let roll = basis.y.z.atan2(basis.z.z);
    let yaw = basis.x.y.atan2(basis.x.x);
    Vec3::new(roll.to_degrees(), pitch.to_degrees(), yaw.to_degrees())
}

/// The basis of a rotation given as pitch, yaw and roll in degrees.
pub fn basis_from_euler(euler: Vec3) -> Basis {
    let around_x = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), euler.x.to_radians());
    let around_y = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), euler.y.to_radians());
    let around_z = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), euler.z.to_radians());
    (around_z * around_y * around_x).normalize().to_basis()
}

/// Sets a property of a component record, appending it when absent.
fn put_property(component: &mut ComponentRecord, key: &str, value: &PropertyValue) {
    match component
        .properties
        .iter_mut()
        .find(|entry| entry.key == key)
    {
        Some(entry) => entry.value.clone_from(value),
        None => component.properties.push(PropertyEntry {
            key: key.to_owned(),
            value: value.clone(),
        }),
    }
}

impl EntityChange {
    /// Applies the change to a record.
    pub fn apply(&self, record: &mut EntityRecord) {
        match self {
            Self::Name(name) => record.name.clone_from(name),
            Self::Active(active) => record.active = *active,
            Self::Position(position) => record.transform.origin = *position,
            Self::Rotation(euler) => record.transform.basis = basis_from_euler(*euler),
            Self::Property {
                component,
                key,
                value,
            } => {
                if let Some(part) = record
                    .components
                    .iter_mut()
                    .find(|part| part.id == *component)
                {
                    put_property(part, key, value);
                }
            }
        }
    }

    /// The name of the undo entry; `section` names the component type.
    pub fn undo_name(&self, section: &str) -> String {
        match self {
            Self::Name(_) => "Rename".to_owned(),
            Self::Active(_) => "Activate".to_owned(),
            Self::Position(_) => "Move".to_owned(),
            Self::Rotation(_) => "Rotate".to_owned(),
            Self::Property { .. } => section.to_owned(),
        }
    }

    /// How much of the realized scene the committed edit invalidates.
    pub const fn change(&self) -> DocumentChange {
        match self {
            Self::Property { .. } => DocumentChange::Structure,
            _ => DocumentChange::Node,
        }
    }
}

impl InstanceChange {
    /// Applies the change to a record.
    pub fn apply(&self, record: &mut PrefabInstanceRecord) {
        match self {
            Self::Name(name) => record.name.clone_from(name),
            Self::Active(active) => record.active = *active,
            Self::Position(position) => record.transform.origin = *position,
            Self::Rotation(euler) => record.transform.basis = basis_from_euler(*euler),
            Self::Override {
                entity,
                component,
                key,
                value,
            } => {
                let existing = record.overrides.iter_mut().find(|existing| {
                    existing.entity == *entity
                        && existing.component == *component
                        && existing.property == *key
                });
                match existing {
                    Some(existing) => existing.value.clone_from(&**value),
                    None => record.overrides.push(PropertyOverride {
                        entity: *entity,
                        component: *component,
                        property: key.clone(),
                        value: (**value).clone(),
                    }),
                }
            }
        }
    }

    /// The name of the undo entry.
    pub const fn undo_name(&self) -> &'static str {
        match self {
            Self::Name(_) => "Rename",
            Self::Active(_) => "Activate",
            Self::Position(_) => "Move",
            Self::Rotation(_) => "Rotate",
            Self::Override { .. } => "Override",
        }
    }

    /// How much of the realized scene the committed edit invalidates.
    pub const fn change(&self) -> DocumentChange {
        match self {
            Self::Override { .. } => DocumentChange::Structure,
            _ => DocumentChange::Node,
        }
    }
}

impl EditTracker {
    /// Folds one step on an entity into the document.
    pub fn entity_step(
        &mut self,
        document: &mut Document,
        key: EditKey,
        step: Step<EntityChange>,
        section: &str,
    ) {
        let Some(current) = document.content().find_entity(key.node).cloned() else {
            return;
        };
        match step {
            Step::Started => {
                self.clear();
                self.key = Some(key);
                self.entity_before = Some(current);
            }
            Step::Streamed(change) => {
                if !self.active(key) {
                    self.clear();
                    self.key = Some(key);
                    self.entity_before = Some(current.clone());
                }
                let mut working = current;
                change.apply(&mut working);
                document.preview_entity(key.node, &working);
            }
            Step::Changed(change) => {
                let mut working = current.clone();
                change.apply(&mut working);
                if self.active(key) {
                    document.preview_entity(key.node, &working);
                } else if working != current {
                    document.apply(Command::set_entity(
                        current,
                        working,
                        change.undo_name(section),
                        change.change(),
                    ));
                }
            }
            Step::Ended { committed } => {
                if !self.active(key) {
                    return;
                }
                let before = self.entity_before.take();
                self.clear();
                let Some(before) = before else {
                    return;
                };
                if !committed {
                    document.preview_entity(key.node, &before);
                } else if before != current {
                    let name = if before.name != current.name {
                        "Rename"
                    } else if before.active != current.active {
                        "Activate"
                    } else if before.transform != current.transform {
                        "Transform"
                    } else {
                        section
                    };
                    let change = if before.components == current.components {
                        DocumentChange::Node
                    } else {
                        DocumentChange::Structure
                    };
                    document.apply(Command::set_entity(before, current, name, change));
                }
            }
        }
    }

    /// Folds one step on a prefab instance into the document.
    pub fn instance_step(
        &mut self,
        document: &mut Document,
        key: EditKey,
        step: Step<InstanceChange>,
    ) {
        let Some(current) = document.content().find_instance(key.node).cloned() else {
            return;
        };
        match step {
            Step::Started => {
                self.clear();
                self.key = Some(key);
                self.instance_before = Some(current);
            }
            Step::Streamed(change) => {
                if !self.active(key) {
                    self.clear();
                    self.key = Some(key);
                    self.instance_before = Some(current.clone());
                }
                let mut working = current;
                change.apply(&mut working);
                document.preview_instance(key.node, &working);
            }
            Step::Changed(change) => {
                let mut working = current.clone();
                change.apply(&mut working);
                if self.active(key) {
                    document.preview_instance(key.node, &working);
                } else if working != current {
                    document.apply(Command::set_instance(
                        current,
                        working,
                        change.undo_name(),
                        change.change(),
                    ));
                }
            }
            Step::Ended { committed } => {
                if !self.active(key) {
                    return;
                }
                let before = self.instance_before.take();
                self.clear();
                let Some(before) = before else {
                    return;
                };
                if !committed {
                    document.preview_instance(key.node, &before);
                } else if before != current {
                    let change = if before.overrides == current.overrides {
                        DocumentChange::Node
                    } else {
                        DocumentChange::Structure
                    };
                    let name = if before.overrides == current.overrides {
                        "Edit Instance"
                    } else {
                        "Override"
                    };
                    document.apply(Command::set_instance(before, current, name, change));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voxel_authoring::document::{DocumentKind, make_entity};
    use voxel_document::PropertyType;

    /// A scene document holding one entity with one float component property.
    fn document_with_entity() -> (Document, Guid, Guid) {
        let mut document = Document::default();
        let mut entity = make_entity("Box");
        let component = ComponentRecord {
            id: Guid::generate(),
            kind: "test.thing".to_owned(),
            properties: vec![PropertyEntry {
                key: "size".to_owned(),
                value: PropertyValue {
                    number: 1.0,
                    ..PropertyValue::of_kind(PropertyType::Float)
                },
            }],
            ..ComponentRecord::default()
        };
        let component_id = component.id;
        entity.components.push(component);
        let id = entity.id;
        let mut state = document.state().clone();
        state.content.entities.push(entity);
        document.apply(Command::replace_state(state, "Add", id));
        assert_eq!(document.kind(), DocumentKind::Scene);
        (document, id, component_id)
    }

    /// A float property change.
    fn size(component: Guid, number: f32) -> EntityChange {
        EntityChange::Property {
            component,
            key: "size".to_owned(),
            value: Box::new(PropertyValue {
                number,
                ..PropertyValue::of_kind(PropertyType::Float)
            }),
        }
    }

    /// The size property of the entity.
    fn read_size(document: &Document, id: Guid) -> f32 {
        document
            .content()
            .find_entity(id)
            .and_then(|entity| entity.components.first())
            .and_then(|part| part.properties.first())
            .map_or(f32::NAN, |entry| entry.value.number)
    }

    /// A drag previews every value and leaves one undo entry.
    #[test]
    fn a_drag_is_one_undo_entry() {
        let (mut document, id, component) = document_with_entity();
        let depth = document.history().depth();
        let mut tracker = EditTracker::default();
        let key = EditKey::new(id, "size");
        tracker.entity_step(&mut document, key, Step::Started, "Thing");
        for value in [2.0, 3.0, 4.0] {
            tracker.entity_step(
                &mut document,
                key,
                Step::Changed(size(component, value)),
                "Thing",
            );
            assert_eq!(read_size(&document, id), value);
            assert_eq!(document.history().depth(), depth);
        }
        tracker.entity_step(&mut document, key, Step::Ended { committed: true }, "Thing");
        assert_eq!(document.history().depth(), depth + 1);
        assert_eq!(read_size(&document, id), 4.0);
        document.undo();
        assert_eq!(read_size(&document, id), 1.0);
        assert!(!tracker.busy());
    }

    /// An abandoned drag restores the value and records nothing.
    #[test]
    fn an_abandoned_drag_restores() {
        let (mut document, id, component) = document_with_entity();
        let depth = document.history().depth();
        let mut tracker = EditTracker::default();
        let key = EditKey::new(id, "size");
        tracker.entity_step(&mut document, key, Step::Started, "Thing");
        tracker.entity_step(
            &mut document,
            key,
            Step::Changed(size(component, 9.0)),
            "Thing",
        );
        tracker.entity_step(
            &mut document,
            key,
            Step::Ended { committed: false },
            "Thing",
        );
        assert_eq!(read_size(&document, id), 1.0);
        assert_eq!(document.history().depth(), depth);
    }

    /// A change outside a gesture is a complete edit.
    #[test]
    fn a_lone_change_is_an_edit() {
        let (mut document, id, component) = document_with_entity();
        let depth = document.history().depth();
        let mut tracker = EditTracker::default();
        let key = EditKey::new(id, "size");
        tracker.entity_step(
            &mut document,
            key,
            Step::Changed(size(component, 5.0)),
            "Thing",
        );
        assert_eq!(read_size(&document, id), 5.0);
        assert_eq!(document.history().depth(), depth + 1);
        assert_eq!(document.history().undo_name(), "Thing");
    }

    /// Typing streams changes into one entry committed by the end.
    #[test]
    fn typing_is_one_entry() {
        let (mut document, id, _) = document_with_entity();
        let depth = document.history().depth();
        let mut tracker = EditTracker::default();
        let key = EditKey::new(id, "name");
        for text in ["B", "Bo", "Box2"] {
            tracker.entity_step(
                &mut document,
                key,
                Step::Streamed(EntityChange::Name(text.to_owned())),
                "",
            );
        }
        tracker.entity_step(&mut document, key, Step::Ended { committed: true }, "");
        assert_eq!(document.history().depth(), depth + 1);
        assert_eq!(document.history().undo_name(), "Rename");
        document.undo();
        let name = document.content().find_entity(id).map(|e| e.name.clone());
        assert_eq!(name.as_deref(), Some("Box"));
    }

    /// Overrides accumulate on the instance and a repeat replaces the value.
    #[test]
    fn overrides_replace_in_place() {
        let mut record = PrefabInstanceRecord::default();
        let value = |number: f32| PropertyValue {
            number,
            ..PropertyValue::of_kind(PropertyType::Float)
        };
        let change = |number: f32| InstanceChange::Override {
            entity: Guid::generate(),
            component: Guid::NONE,
            key: "a".to_owned(),
            value: Box::new(value(number)),
        };
        let first = change(1.0);
        first.apply(&mut record);
        first.apply(&mut record);
        assert_eq!(record.overrides.len(), 1);
    }

    /// Euler angles survive a trip through a basis.
    #[test]
    fn euler_round_trips() {
        let euler = Vec3::new(10.0, 20.0, 30.0);
        let back = euler_degrees(&basis_from_euler(euler));
        assert!((back.x - 10.0).abs() < 1e-3);
        assert!((back.y - 20.0).abs() < 1e-3);
        assert!((back.z - 30.0).abs() < 1e-3);
    }
}
