//! Property rows: the editor's replacement of the C++ `property_table`, and the
//! API subsystem inspectors are written against.
//!
//! # Writing an inspector
//!
//! An [`InspectorContribution`](crate::app::subsystem::InspectorContribution)
//! returns the rows of a component. It is handed a [`RowContext`], which knows
//! the open document, the theme and the state widgets keep between frames:
//!
//! ```ignore
//! fn inspect(&self, cx: &RowContext<'_>, target: ComponentTarget) -> Vec<PropertyRow<Message>> {
//!     let mut rows = cx.component_rows(target);
//!     rows.push(cx.readonly("Duration", "2.5 s"));
//!     rows
//! }
//! ```
//!
//! Three levels, from least to most work:
//!
//! 1. [`RowContext::component_rows`] gives the schema-driven row of every
//!    property of the component, for every `PropertyType`: checkbox, drag
//!    numbers with the schema's range and step, text field, enum combo, vector
//!    and rotation drags, colour editor, asset slot (accepts assets dragged
//!    from the Project panel) and entity combo.
//! 2. [`RowContext::property_row`] and [`RowContext::property_widget`] give one
//!    schema row, or just its widget, so an inspector can reorder rows, skip
//!    some, relabel them or show them conditionally.
//! 3. The typed widget builders ([`RowContext::number`], [`RowContext::vector`],
//!    [`RowContext::text`], [`RowContext::toggle`], [`RowContext::color`],
//!    [`RowContext::choice`], [`RowContext::asset`], [`RowContext::entity`])
//!    build a widget from a current value and a closure that turns what the user
//!    does into a [`Message`]. They know nothing of the document, so they also
//!    serve values that are not component properties. Wrap the widget with
//!    [`property_row`], or the whole row with [`RowContext::row`].
//!
//! Edits of a component property are routed through
//! [`property_table_edit`](super::property_table_edit): dragging previews the
//! document live and ends as one undo entry, a typed or chosen value is one
//! entry. A subsystem never mutates the document itself.
//!
//! Every widget needs an id string that is unique among the widgets on screen
//! and stable across frames; rows of component properties derive theirs from the
//! component and the property key.

use std::rc::Rc;

use voxel_authoring::document::ComponentTarget;
use voxel_authoring::document::nodes::{node_name, node_order};
use voxel_document::{
    AssetReference, Color, ComponentRecord, EntityReference, Guid, PropertySchema, PropertyType,
    PropertyValue,
};
use voxel_gui::{
    ComboItem, Element, FocusId, Interactive, IntoElement, NumberFormat, Rgba, Styled, Theme,
    ValueRange, checkbox, color_edit, combo, div, drag_value, field, text, vector_drag,
};
use voxel_math::{Quat, Vec3};

pub use voxel_gui::{PropertyRow, property_row, property_span, property_table};

use super::inspector_state::WidgetStates;
use super::payload::Dragged;
use super::property_table_edit::{Step, basis_from_euler, euler_degrees};
use crate::app::context::EditorContext;
use crate::app::message::Message;

/// What a widget sends for a step of a component property edit.
pub type EmitProperty = Rc<dyn Fn(Step<PropertyValue>) -> Message>;

/// A boxed element of the editor's message type.
pub type Widget = Box<dyn Element<Message>>;

/// Where a component property lives: on an entity of the document, or as an
/// override on a prefab instance.
#[derive(Clone, Debug, PartialEq)]
pub enum PropertyTarget {
    /// A property of a component of an entity of the document.
    Entity {
        /// The entity.
        entity: Guid,
        /// The component.
        component: Guid,
        /// The property key.
        key: Rc<str>,
        /// The component type's label, for the undo entry.
        section: Rc<str>,
    },
    /// An override of a property of a prefab component.
    Override {
        /// The prefab instance.
        instance: Guid,
        /// The prefab entity.
        entity: Guid,
        /// The prefab component.
        component: Guid,
        /// The property key.
        key: Rc<str>,
    },
}

impl PropertyTarget {
    /// The node whose record the edit changes.
    pub const fn node(&self) -> Guid {
        match self {
            Self::Entity { entity, .. } => *entity,
            Self::Override { instance, .. } => *instance,
        }
    }

    /// The property key.
    pub fn key(&self) -> &str {
        match self {
            Self::Entity { key, .. } | Self::Override { key, .. } => key,
        }
    }
}

/// Whether the rows edit entities of the document or the overrides of a prefab
/// instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Component properties of the entities of the document.
    Entity,
    /// Overrides on a prefab instance.
    Instance(Guid),
}

/// What property rows are built from: the document, the theme and the state of
/// the widgets.
pub struct RowContext<'a> {
    /// The look of the interface.
    theme: &'a Theme,
    /// The editor state, for the document, registry and assets.
    context: &'a EditorContext,
    /// The state widgets keep between frames.
    states: &'a WidgetStates,
    /// What edits change.
    scope: Scope,
    /// The label of the component type being edited.
    section: Rc<str>,
}

/// The widget colour of a document colour.
fn rgba_of(color: Color) -> Rgba {
    Rgba::new(color.r, color.g, color.b, 1.0)
}

/// The document colour of a widget colour.
fn color_of(rgba: Rgba) -> Color {
    Color::new(rgba.r, rgba.g, rgba.b)
}

/// The words shown for an asset reference: its project path, `none`, or
/// `missing` followed by the last known path or identity.
pub fn reference_label(context: &EditorContext, reference: &AssetReference) -> String {
    if !reference.asset.valid() {
        return "none".to_owned();
    }
    let path = context.assets.index().path_for(reference.asset);
    if !path.is_empty() {
        return path.to_owned();
    }
    if reference.last_known_path.is_empty() {
        format!("missing {}", reference.asset.to_text())
    } else {
        format!("missing {}", reference.last_known_path)
    }
}

/// The value a property of a type has when a component lacks it or has it
/// with another type.
pub fn property_text_of(value: &PropertyValue) -> String {
    format!("{} item(s)", value.items.len())
}

impl<'a> RowContext<'a> {
    /// A context for rows that edit the entities of the current document.
    pub fn new(theme: &'a Theme, context: &'a EditorContext, states: &'a WidgetStates) -> Self {
        Self {
            theme,
            context,
            states,
            scope: Scope::Entity,
            section: Rc::from(""),
        }
    }

    /// The context with edits going to the overrides of a prefab instance.
    #[must_use]
    pub fn for_instance(mut self, instance: Guid) -> Self {
        self.scope = Scope::Instance(instance);
        self
    }

    /// The context with the label undo entries of property edits carry.
    #[must_use]
    pub fn section(mut self, label: &str) -> Self {
        self.section = Rc::from(label);
        self
    }

    /// The theme the rows are drawn with.
    pub const fn theme(&self) -> &Theme {
        self.theme
    }

    /// The editor context: documents, registry and assets.
    pub const fn editor(&self) -> &EditorContext {
        self.context
    }

    /// What the edits of this context change.
    pub const fn scope(&self) -> Scope {
        self.scope
    }

    /// The edit target of a property of a component.
    pub fn target_of(&self, target: &ComponentTarget, key: &str) -> PropertyTarget {
        match self.scope {
            Scope::Entity => PropertyTarget::Entity {
                entity: target.entity,
                component: target.component,
                key: Rc::from(key),
                section: self.section.clone(),
            },
            Scope::Instance(instance) => PropertyTarget::Override {
                instance,
                entity: target.entity,
                component: target.component,
                key: Rc::from(key),
            },
        }
    }

    /// The id of the widget of a property.
    fn property_id(&self, target: &ComponentTarget, key: &str) -> String {
        format!(
            "prop/{}/{}/{}",
            target.entity.to_text(),
            target.component.to_text(),
            key
        )
    }

    /// The component of the current document a target names.
    pub fn component(&self, target: &ComponentTarget) -> Option<&'a ComponentRecord> {
        let document = self.context.documents.current()?;
        document
            .content()
            .find_entity(target.entity)?
            .components
            .iter()
            .find(|part| part.id == target.component)
    }

    /// A row with a label and a widget.
    pub fn row(&self, label: &str, widget: impl IntoElement<Message>) -> PropertyRow<Message> {
        property_row(label, widget)
    }

    /// A row showing dimmed, non-editable text.
    pub fn readonly(&self, label: &str, value: &str) -> PropertyRow<Message> {
        property_row(label, text(value.to_owned()).secondary().truncate())
    }

    /// A number box dragged sideways or typed into.
    pub fn number(
        &self,
        id: &str,
        value: f64,
        speed: f64,
        range: ValueRange,
        format: NumberFormat,
        emit: impl Fn(Step<f64>) -> Message + 'static,
    ) -> Widget {
        let focus = FocusId::named(id);
        Box::new(
            drag_value::<Message>(focus, self.states.drags.get(focus), value)
                .speed(speed)
                .range(range)
                .format(format)
                .on_gesture(move |gesture| emit(gesture.into())),
        )
    }

    /// Three axis-coloured number boxes for a vector.
    pub fn vector(
        &self,
        id: &str,
        value: Vec3,
        speed: f64,
        emit: impl Fn(Step<Vec3>) -> Message + 'static,
    ) -> Widget {
        let focus = FocusId::named(id);
        let states = [0_u64, 1, 2].map(|axis| self.states.drags.get(focus.indexed(axis)));
        Box::new(
            vector_drag::<Message>(
                focus,
                states,
                [f64::from(value.x), f64::from(value.y), f64::from(value.z)],
            )
            .speed(speed)
            .on_gesture(move |axis, gesture| {
                emit(Step::from(gesture).map(|number| {
                    let mut next = value;
                    let number = number as f32;
                    match axis {
                        0 => next.x = number,
                        1 => next.y = number,
                        _ => next.z = number,
                    }
                    next
                }))
            }),
        )
    }

    /// A single-line text field. The text is committed with Enter or when the
    /// field loses focus; Escape abandons it.
    pub fn text(
        &self,
        id: &str,
        value: &str,
        placeholder: &str,
        emit: impl Fn(Step<String>) -> Message + 'static,
    ) -> Widget {
        let focus = FocusId::named(id);
        let handle = self.states.field(focus, value);
        let emit = Rc::new(emit);
        let on_change = emit.clone();
        let on_commit = emit.clone();
        let mut input = field::<Message>(focus, handle)
            .on_change(move |text| on_change(Step::Streamed(text.to_owned())))
            .on_commit(move |_| on_commit(Step::Ended { committed: true }))
            .on_cancel(move || emit(Step::Ended { committed: false }));
        if !placeholder.is_empty() {
            input = input.placeholder(placeholder);
        }
        Box::new(input)
    }

    /// A check box.
    pub fn toggle(&self, value: bool, emit: impl Fn(bool) -> Message + 'static) -> Widget {
        Box::new(checkbox::<Message>("", value).on_toggle(emit))
    }

    /// A colour swatch with a picker.
    pub fn color(
        &self,
        id: &str,
        value: Color,
        emit: impl Fn(Step<Color>) -> Message + 'static,
    ) -> Widget {
        let focus = FocusId::named(id);
        Box::new(
            color_edit::<Message>(focus, self.states.colors.get(focus), rgba_of(value))
                .on_gesture(move |gesture| emit(Step::from(gesture).map(color_of))),
        )
    }

    /// A choice from a list of labels; `emit` gets the position chosen.
    pub fn choice(
        &self,
        id: &str,
        items: Vec<String>,
        selected: Option<usize>,
        emit: impl Fn(usize) -> Message + 'static,
    ) -> Widget {
        let focus = FocusId::named(id);
        let searchable = items.len() > 12;
        let mut input = combo::<Message, ComboItem>(
            focus,
            self.states.combos.get(focus),
            items.into_iter().map(ComboItem::new),
            selected,
        )
        .on_select(emit);
        if searchable {
            input = input.searchable();
        }
        Box::new(input)
    }

    /// A slot showing an asset reference, which accepts assets dragged from
    /// the Project panel; `emit` gets the project-relative path dropped.
    pub fn asset(
        &self,
        reference: &AssetReference,
        emit: impl Fn(String) -> Message + 'static,
    ) -> Widget {
        let theme = self.theme;
        let palette = theme.palette;
        let label = reference_label(self.context, reference);
        let missing = reference.asset.valid() && label.starts_with("missing");
        let words = if missing {
            text(label.clone()).color(palette.error).truncate()
        } else if reference.asset.valid() {
            text(label.clone()).truncate()
        } else {
            text(label.clone()).secondary().truncate()
        };
        Box::new(
            div::<Message>()
                .h(theme.control_height())
                .px(theme.metrics.frame_padding.left)
                .items_center()
                .rounded(theme.metrics.radius)
                .bg(palette.input_field)
                .border(theme.metrics.border, palette.border)
                .hover_bg(palette.input_hovered)
                .tooltip(label)
                .drop_target::<Dragged>(
                    |dragged| matches!(dragged, Dragged::Asset(_)),
                    move |dragged, _| match dragged {
                        Dragged::Asset(path) => emit(path.clone()),
                        Dragged::Nodes(_) => Message::Noop,
                    },
                )
                .child(words),
        )
    }

    /// A combo over the nodes of the current document and `none`; `emit` gets
    /// the node chosen, unset for none.
    pub fn entity(
        &self,
        id: &str,
        current: Guid,
        emit: impl Fn(Guid) -> Message + 'static,
    ) -> Option<Widget> {
        let document = self.context.documents.current()?;
        let mut nodes = vec![Guid::NONE];
        let mut labels = vec!["none".to_owned()];
        for node in node_order(document.content()) {
            nodes.push(node.id);
            labels.push(node_name(document.content(), node.id).to_owned());
        }
        let selected = nodes.iter().position(|node| *node == current).or(Some(0));
        Some(self.choice(id, labels, selected, move |index| {
            emit(nodes.get(index).copied().unwrap_or(Guid::NONE))
        }))
    }

    /// The widget of one property value of a component, bound to the edits of
    /// this context. Arrays have no widget; they show their item count.
    pub fn property_widget(
        &self,
        target: &ComponentTarget,
        property: &PropertySchema,
        current: &PropertyValue,
    ) -> Widget {
        let id = self.property_id(target, &property.key);
        let edit = self.target_of(target, &property.key);
        let emit: EmitProperty = {
            let edit = edit.clone();
            Rc::new(move |step| {
                super::inspector::message(super::inspector::Message::Property(Box::new(
                    super::inspector::PropertyEdit {
                        target: edit.clone(),
                        step,
                    },
                )))
            })
        };
        let value_of = |kind: PropertyType| PropertyValue::of_kind(kind);
        match current.kind {
            PropertyType::Bool => self.toggle(current.boolean, move |on| {
                emit(Step::Changed(PropertyValue {
                    boolean: on,
                    ..value_of(PropertyType::Bool)
                }))
            }),
            PropertyType::Int => self.number(
                &id,
                current.integer as f64,
                f64::from(property.step.max(1.0)),
                ValueRange::optional(f64::from(property.minimum), f64::from(property.maximum)),
                NumberFormat::integer(),
                move |step| {
                    emit(step.map(|number| PropertyValue {
                        integer: number as i64,
                        ..value_of(PropertyType::Int)
                    }))
                },
            ),
            PropertyType::Float => self.number(
                &id,
                f64::from(current.number),
                if property.step <= 0.0 {
                    0.01
                } else {
                    f64::from(property.step)
                },
                ValueRange::optional(f64::from(property.minimum), f64::from(property.maximum)),
                NumberFormat::decimals(3),
                move |step| {
                    emit(step.map(|number| PropertyValue {
                        number: number as f32,
                        ..value_of(PropertyType::Float)
                    }))
                },
            ),
            PropertyType::String => self.text(&id, &current.text, "", move |step| {
                emit(step.map(|text| PropertyValue {
                    text,
                    ..value_of(PropertyType::String)
                }))
            }),
            PropertyType::Enum => {
                let keys: Vec<String> = property
                    .options
                    .iter()
                    .map(|option| option.key.clone())
                    .collect();
                let labels = property
                    .options
                    .iter()
                    .map(|option| option.label.clone())
                    .collect();
                let selected = keys.iter().position(|key| *key == current.text);
                self.choice(&id, labels, selected.or(Some(0)), move |index| {
                    emit(Step::Changed(PropertyValue {
                        text: keys.get(index).cloned().unwrap_or_default(),
                        ..value_of(PropertyType::Enum)
                    }))
                })
            }
            PropertyType::Vec3 => self.vector(&id, current.vector, 0.01, move |step| {
                emit(step.map(|vector| PropertyValue {
                    vector,
                    ..value_of(PropertyType::Vec3)
                }))
            }),
            PropertyType::Color => self.color(&id, current.color, move |step| {
                emit(step.map(|color| PropertyValue {
                    color,
                    ..value_of(PropertyType::Color)
                }))
            }),
            PropertyType::Rotation => {
                let euler = euler_degrees(&current.rotation.to_basis());
                self.vector(&id, euler, 0.5, move |step| {
                    emit(step.map(|euler| PropertyValue {
                        rotation: Quat::from_basis(basis_from_euler(euler)),
                        ..value_of(PropertyType::Rotation)
                    }))
                })
            }
            PropertyType::Transform => {
                let base = current.transform;
                self.vector(&id, base.origin, 0.01, move |step| {
                    emit(step.map(|origin| {
                        let mut transform = base;
                        transform.origin = origin;
                        PropertyValue {
                            transform,
                            ..value_of(PropertyType::Transform)
                        }
                    }))
                })
            }
            PropertyType::AssetRef => self.asset(&current.asset, move |path| {
                super::inspector::message(super::inspector::Message::AssetDropped {
                    target: edit.clone(),
                    path,
                })
            }),
            PropertyType::EntityRef | PropertyType::ComponentRef => {
                let kind = current.kind;
                let known = current.clone();
                let chosen = self.entity(&id, current.entity.entity, move |node| {
                    emit(Step::Changed(PropertyValue {
                        entity: EntityReference {
                            instances: Vec::new(),
                            entity: node,
                        },
                        ..known.clone()
                    }))
                });
                chosen.unwrap_or_else(|| Box::new(text(format!("{kind:?}")).secondary()) as Widget)
            }
            PropertyType::Array => Box::new(text(property_text_of(current)).secondary()),
        }
    }

    /// The row of the property `key` of a component, with the value it holds
    /// or, when the component lacks it, the schema default.
    pub fn property_row(&self, target: ComponentTarget, key: &str) -> Option<PropertyRow<Message>> {
        let component = self.component(&target)?;
        let schema = self.context.registry.find(&component.kind)?;
        let property = schema.find_property(key)?;
        Some(self.schema_row(&target, component, property))
    }

    /// The row of a schema property of a component.
    fn schema_row(
        &self,
        target: &ComponentTarget,
        component: &ComponentRecord,
        property: &PropertySchema,
    ) -> PropertyRow<Message> {
        let label = if property.label.is_empty() {
            property.key.as_str()
        } else {
            property.label.as_str()
        };
        let held = component
            .properties
            .iter()
            .find(|entry| entry.key == property.key)
            .map(|entry| &entry.value);
        match held {
            Some(value) if value.kind != property.kind => self.readonly(label, "unavailable"),
            Some(value) => property_row(label, self.property_widget(target, property, value)),
            None => property_row(
                label,
                self.property_widget(target, property, &property.default_value),
            ),
        }
    }

    /// The schema-driven rows of every property of a component, in schema
    /// order: a property of another type than its schema shows as unavailable
    /// and a missing one shows its default.
    pub fn component_rows(&self, target: ComponentTarget) -> Vec<PropertyRow<Message>> {
        let Some(component) = self.component(&target) else {
            return Vec::new();
        };
        let Some(schema) = self.context.registry.find(&component.kind) else {
            return Vec::new();
        };
        schema
            .properties
            .iter()
            .map(|property| self.schema_row(&target, component, property))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reference to nothing reads `none` and a lost one reads `missing`.
    #[test]
    fn references_read_plainly() {
        let context = EditorContext::default();
        assert_eq!(
            reference_label(&context, &AssetReference::default()),
            "none"
        );
        let lost = AssetReference {
            asset: Guid::generate(),
            last_known_path: "a/b.vox".to_owned(),
        };
        assert_eq!(reference_label(&context, &lost), "missing a/b.vox");
    }

    /// The edit target of a property follows the scope.
    #[test]
    fn targets_follow_the_scope() {
        let theme = Theme::dark(voxel_gui::Accent::Amber);
        let context = EditorContext::default();
        let states = WidgetStates::default();
        let entity = Guid::generate();
        let component = Guid::generate();
        let target = ComponentTarget { entity, component };
        let rows = RowContext::new(&theme, &context, &states).section("Thing");
        assert!(matches!(
            rows.target_of(&target, "size"),
            PropertyTarget::Entity { .. }
        ));
        let instance = Guid::generate();
        let rows = RowContext::new(&theme, &context, &states).for_instance(instance);
        let edit = rows.target_of(&target, "size");
        assert_eq!(edit.node(), instance);
        assert_eq!(edit.key(), "size");
    }
}
