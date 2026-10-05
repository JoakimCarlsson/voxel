//! The inspector panel: the identity, transform and components of the selected
//! node, the overrides of a selected prefab instance, and the settings of a
//! scene document.
//!
//! The view is a function of the editor state. Every edit is a [`Message`]
//! whose handler runs it through `voxel_authoring` on the current document, so
//! the panel never mutates a document directly; dragging a value previews the
//! document live and ends as one undo entry (see
//! [`property_table_edit`](super::property_table_edit)).
//!
//! A component section is a header (enable check, icon, name, a menu with
//! reset, remove, move, copy and paste, drag to reorder) over a property table.
//! The table comes from the component type's
//! [`InspectorContribution`](crate::app::subsystem::InspectorContribution) when
//! a subsystem registered one, else from the schema-driven rows of
//! [`RowContext::component_rows`](super::property_table::RowContext::component_rows).

use std::path::Path;
use std::rc::Rc;

use voxel_authoring::document::{
    Command, ComponentTarget, Document, DocumentChange, added_component, can_add_component,
    clear_instance_override, load_document, move_component, orphaned_overrides,
    paste_component_values, removed_component, reset_component, set_component_enabled,
};
use voxel_document::{
    AssetReference, ComponentRecord, ComponentSchema, EntityDocument, EntityRecord, Guid,
    PrefabInstanceRecord, PropertyType, PropertyValue, find_override,
};
use voxel_gui::{
    FocusId, Ghost, Interactive, MenuItem, Placement, Point, Popup, Side, Styled, anchored, button,
    collapsing_header, context_menu, div, field, h_flex, icon_button, icons, menu_item,
    menu_separator, property_row, property_table, scroll_area, selectable, separator_text, text,
    v_flex,
};

use super::hierarchy_logic::component_glyph;
use super::inspector_settings::{SettingsEdit, groups};
use super::inspector_state::CachedPrefab;
use super::property_table::{PropertyTarget, RowContext};
use super::property_table_edit::{EditKey, EntityChange, InstanceChange, Step, euler_degrees};
use super::registry::View;
use crate::app::message::Message as AppMessage;
use crate::app::state::EditorState;

/// What a component's menu can do; the menu sends one and the handler runs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComponentCommand {
    /// Enables the component.
    Enable,
    /// Disables the component.
    Disable,
    /// Resets its values to the type defaults.
    Reset,
    /// Removes it.
    Remove,
    /// Removes it and the components that require it.
    RemoveWithDependents,
    /// Moves it one place up.
    MoveUp,
    /// Moves it one place down.
    MoveDown,
    /// Copies it to the panel's clipboard.
    Copy,
    /// Pastes the copied values onto it.
    Paste,
}

/// What a component header carries while it is dragged to reorder.
#[derive(Clone, Copy, Debug)]
pub struct ComponentDrag(pub Guid);

/// A step of an edit of a component property.
#[derive(Clone)]
pub struct PropertyEdit {
    /// The property.
    pub target: PropertyTarget,
    /// What the user did.
    pub step: Step<PropertyValue>,
}

/// A message of the inspector panel.
#[derive(Clone)]
pub enum Message {
    /// Nothing; sent where a handler must answer something.
    Noop,
    /// A step of an edit of a component property.
    Property(Box<PropertyEdit>),
    /// An asset was dropped on an asset property; the path is resolved to an
    /// identity here.
    AssetDropped {
        /// The property.
        target: PropertyTarget,
        /// The project-relative path of the asset.
        path: String,
    },
    /// Removes an override from a prefab instance.
    Revert(PropertyTarget),
    /// A step of an edit of an entity's name, active flag or transform.
    Entity {
        /// The widget edited.
        key: EditKey,
        /// The undo entry label for a component edit.
        section: Rc<str>,
        /// What the user did.
        step: Step<EntityChange>,
    },
    /// A step of an edit of a prefab instance's name, flag or transform.
    Instance {
        /// The widget edited.
        key: EditKey,
        /// What the user did.
        step: Step<InstanceChange>,
    },
    /// A step of an edit of the scene settings.
    Settings {
        /// What the user did.
        step: Step<SettingsEdit>,
    },
    /// A command of a component's menu.
    Component {
        /// The component.
        target: ComponentTarget,
        /// What to do.
        command: ComponentCommand,
    },
    /// Moves a component to the place of another.
    MoveComponent {
        /// The entity.
        entity: Guid,
        /// The component moved.
        from: Guid,
        /// The component whose place it takes.
        onto: Guid,
    },
    /// Folds or unfolds a section.
    Toggle(String),
    /// Opens or closes the Add Component popup.
    AddMenu(bool),
    /// Adds a component type, with its prerequisites.
    AddComponent(String),
}

/// The application message that carries an inspector message.
pub fn message(message: Message) -> AppMessage {
    AppMessage::Panel(super::Message::Inspector(message))
}

/// The edit key and message for a step of an entity edit.
fn entity_edit(entity: Guid, widget: &str, step: Step<EntityChange>) -> AppMessage {
    message(Message::Entity {
        key: EditKey::new(entity, widget),
        section: Rc::from(""),
        step,
    })
}

/// The edit key and message for a step of an instance edit.
fn instance_edit(instance: Guid, widget: &str, step: Step<InstanceChange>) -> AppMessage {
    message(Message::Instance {
        key: EditKey::new(instance, widget),
        step,
    })
}

/// Sets a property of a component or an override as part of a gesture.
fn apply_property(state: &mut EditorState, target: &PropertyTarget, step: Step<PropertyValue>) {
    let EditorState {
        context, inspector, ..
    } = state;
    let Some(document) = context.documents.current_mut() else {
        return;
    };
    match target {
        PropertyTarget::Entity {
            entity,
            component,
            key,
            section,
        } => {
            let widget = format!("{}/{key}", component.to_text());
            let component = *component;
            let key_name = key.to_string();
            inspector.tracker.entity_step(
                document,
                EditKey::new(*entity, &widget),
                step.map(move |value| EntityChange::Property {
                    component,
                    key: key_name,
                    value: Box::new(value),
                }),
                section,
            );
        }
        PropertyTarget::Override {
            instance,
            entity,
            component,
            key,
        } => {
            let widget = format!("{}/{}/{key}", entity.to_text(), component.to_text());
            let (entity, component, key_name) = (*entity, *component, key.to_string());
            inspector.tracker.instance_step(
                document,
                EditKey::new(*instance, &widget),
                step.map(move |value| InstanceChange::Override {
                    entity,
                    component,
                    key: key_name,
                    value: Box::new(value),
                }),
            );
        }
    }
}

/// Folds a step of a scene settings edit into one undo entry per gesture.
fn apply_settings(state: &mut EditorState, step: Step<SettingsEdit>) {
    let EditorState {
        context, inspector, ..
    } = state;
    let Some(document) = context.documents.current_mut() else {
        return;
    };
    match step {
        Step::Started => inspector.settings_gesture = Some(false),
        Step::Changed(edit) | Step::Streamed(edit) => {
            if inspector.settings_gesture == Some(true) {
                document.undo();
            }
            let mut settings = document.settings().clone();
            edit.apply(&mut settings);
            document.apply(Command::set_settings(settings, "Scene Settings"));
            if inspector.settings_gesture.is_some() {
                inspector.settings_gesture = Some(true);
            }
        }
        Step::Ended { committed } => {
            if !committed && inspector.settings_gesture == Some(true) {
                document.undo();
            }
            inspector.settings_gesture = None;
        }
    }
}

/// Removes a component as one undo entry; a refusal becomes the panel notice.
fn remove_component(state: &mut EditorState, target: ComponentTarget, with_dependents: bool) {
    let EditorState {
        context, inspector, ..
    } = state;
    let Some(document) = context.documents.current_mut() else {
        return;
    };
    let Some(record) = document.content().find_entity(target.entity).cloned() else {
        return;
    };
    match removed_component(
        &record,
        target.component,
        context.registry.schema_set(),
        with_dependents,
    ) {
        Ok(edit) => {
            inspector.notice.clear();
            document.apply(Command::set_entity(
                record,
                edit.entity,
                "Remove Component",
                DocumentChange::Structure,
            ));
        }
        Err(reason) => inspector.notice = reason,
    }
}

/// Runs a command of a component's menu.
fn run_component_command(
    state: &mut EditorState,
    target: ComponentTarget,
    command: ComponentCommand,
) {
    match command {
        ComponentCommand::Remove => return remove_component(state, target, false),
        ComponentCommand::RemoveWithDependents => return remove_component(state, target, true),
        _ => {}
    }
    let EditorState {
        context, inspector, ..
    } = state;
    let Some(document) = context.documents.current_mut() else {
        return;
    };
    let component = document
        .content()
        .find_entity(target.entity)
        .and_then(|entity| {
            entity
                .components
                .iter()
                .find(|part| part.id == target.component)
        })
        .cloned();
    let Some(component) = component else {
        return;
    };
    match command {
        ComponentCommand::Enable => set_component_enabled(document, &target, true),
        ComponentCommand::Disable => set_component_enabled(document, &target, false),
        ComponentCommand::Reset => {
            reset_component(document, context.registry.schema_set(), &target);
        }
        ComponentCommand::MoveUp => move_component(document, &target, -1),
        ComponentCommand::MoveDown => move_component(document, &target, 1),
        ComponentCommand::Copy => {
            inspector.notice.clear();
            inspector.clipboard = Some(component);
        }
        ComponentCommand::Paste => {
            if let Some(copied) = &inspector.clipboard
                && let Err(reason) = paste_component_values(document, &target, copied)
            {
                inspector.notice = reason;
            }
        }
        ComponentCommand::Remove | ComponentCommand::RemoveWithDependents => {}
    }
}

/// Moves a dragged component to the place of the one it was dropped on.
fn drop_component(state: &mut EditorState, entity: Guid, from: Guid, onto: Guid) {
    if from == onto {
        return;
    }
    let Some(document) = state.context.documents.current_mut() else {
        return;
    };
    let Some(record) = document.content().find_entity(entity) else {
        return;
    };
    let index = |id: Guid| {
        record
            .components
            .iter()
            .position(|part| part.id == id)
            .map_or(0, |position| position as isize)
    };
    let delta = index(onto) - index(from);
    move_component(
        document,
        &ComponentTarget {
            entity,
            component: from,
        },
        delta,
    );
}

/// Adds a component type and its missing prerequisites as one undo entry.
fn add_component(state: &mut EditorState, kind: &str) {
    let EditorState {
        context, inspector, ..
    } = state;
    inspector.add_open = false;
    let Some(document) = context.documents.current_mut() else {
        return;
    };
    let node = document.selection().primary();
    let Some(record) = document.content().find_entity(node).cloned() else {
        return;
    };
    let Some(schema) = context.registry.find(kind).cloned() else {
        return;
    };
    match added_component(&record, &schema, context.registry.schema_set()) {
        Ok(edit) => {
            inspector.notice.clear();
            document.apply(Command::set_entity(
                record,
                edit.entity,
                "Add Component",
                DocumentChange::Structure,
            ));
        }
        Err(reason) => inspector.notice = reason,
    }
}

/// Applies an inspector message.
pub fn update(state: &mut EditorState, message: Message) {
    match message {
        Message::Noop => {}
        Message::Property(edit) => apply_property(state, &edit.target, edit.step),
        Message::AssetDropped { target, path } => {
            let id = state.context.assets.index().id_for(&path);
            if id.valid() {
                let value = PropertyValue {
                    asset: AssetReference {
                        asset: id,
                        last_known_path: path,
                    },
                    ..PropertyValue::of_kind(PropertyType::AssetRef)
                };
                apply_property(state, &target, Step::Changed(value));
            }
        }
        Message::Revert(target) => {
            if let (
                PropertyTarget::Override {
                    instance,
                    entity,
                    component,
                    key,
                },
                Some(document),
            ) = (&target, state.context.documents.current_mut())
            {
                clear_instance_override(
                    document,
                    *instance,
                    &ComponentTarget {
                        entity: *entity,
                        component: *component,
                    },
                    key,
                );
            }
        }
        Message::Entity { key, section, step } => {
            let EditorState {
                context, inspector, ..
            } = state;
            if let Some(document) = context.documents.current_mut() {
                inspector.tracker.entity_step(document, key, step, &section);
            }
        }
        Message::Instance { key, step } => {
            let EditorState {
                context, inspector, ..
            } = state;
            if let Some(document) = context.documents.current_mut() {
                inspector.tracker.instance_step(document, key, step);
            }
        }
        Message::Settings { step } => apply_settings(state, step),
        Message::Component { target, command } => run_component_command(state, target, command),
        Message::MoveComponent { entity, from, onto } => {
            drop_component(state, entity, from, onto);
        }
        Message::Toggle(section) => state.inspector.toggle(&section),
        Message::AddMenu(open) => state.inspector.add_open = open,
        Message::AddComponent(kind) => add_component(state, &kind),
    }
}

/// A warning line in the warning colour.
fn warning(state: &EditorState, words: String) -> impl voxel_gui::Element<AppMessage> + use<> {
    text(words).color(state.theme.palette.warning).wrap()
}

/// A foldable section whose fold state the panel keeps.
fn section(
    state: &EditorState,
    key: &str,
    title: &str,
    default_open: bool,
    body: impl voxel_gui::IntoElement<AppMessage>,
) -> voxel_gui::CollapsingHeader<AppMessage> {
    let open = state.inspector.is_open(key, default_open);
    let key = key.to_owned();
    collapsing_header(title.to_owned(), open)
        .on_toggle(move |_| message(Message::Toggle(key.clone())))
        .body(body)
}

/// The name, active flag and identity of an entity.
fn identity(
    state: &EditorState,
    record: &EntityRecord,
) -> impl voxel_gui::Element<AppMessage> + use<> {
    let cx = RowContext::new(&state.theme, &state.context, &state.inspector.widgets);
    let entity = record.id;
    let name = cx.text(
        &format!("identity/{}/name", entity.to_text()),
        &record.name,
        "",
        move |step| entity_edit(entity, "name", step.map(EntityChange::Name)),
    );
    let active = cx.toggle(record.active, move |on| {
        entity_edit(entity, "active", Step::Changed(EntityChange::Active(on)))
    });
    property_table([
        property_row("Name", name),
        property_row("Active", active),
        cx.readonly("Id", &entity.to_text()),
    ])
}

/// The position and rotation of an entity.
fn entity_transform(
    state: &EditorState,
    record: &EntityRecord,
) -> voxel_gui::CollapsingHeader<AppMessage> {
    let cx = RowContext::new(&state.theme, &state.context, &state.inspector.widgets);
    let entity = record.id;
    let position = cx.vector(
        &format!("transform/{}/position", entity.to_text()),
        record.transform.origin,
        0.01,
        move |step| entity_edit(entity, "position", step.map(EntityChange::Position)),
    );
    let rotation = cx.vector(
        &format!("transform/{}/rotation", entity.to_text()),
        euler_degrees(&record.transform.basis),
        0.5,
        move |step| entity_edit(entity, "rotation", step.map(EntityChange::Rotation)),
    );
    section(
        state,
        "transform",
        "Transform",
        true,
        property_table([
            property_row("Position", position),
            property_row("Rotation", rotation),
        ]),
    )
}

/// The rows of a component whose type has no registered schema.
fn unavailable_rows(
    state: &EditorState,
    component: &ComponentRecord,
) -> voxel_gui::PropertyTable<AppMessage> {
    let cx = RowContext::new(&state.theme, &state.context, &state.inspector.widgets);
    let mut rows = vec![
        cx.readonly("Type", &component.kind),
        cx.readonly("Schema", &component.schema_version.to_string()),
        cx.readonly("Status", "no schema; the data is preserved"),
    ];
    for entry in &component.properties {
        rows.push(cx.readonly(&entry.key, entry.value.kind.key()));
    }
    property_table(rows)
}

/// The menu of a component.
fn component_menu(
    state: &EditorState,
    target: ComponentTarget,
    component: &ComponentRecord,
    schema: Option<&ComponentSchema>,
    first: bool,
    last: bool,
) -> Vec<MenuItem<AppMessage>> {
    let item = |label: &str, glyph: char, command: ComponentCommand, enabled: bool| {
        menu_item(label, message(Message::Component { target, command }))
            .icon(glyph)
            .enabled(enabled)
    };
    let known = schema.is_some();
    let removable = schema.is_some_and(|schema| schema.removable);
    let pasteable = state
        .inspector
        .clipboard
        .as_ref()
        .is_some_and(|copied| copied.kind == component.kind);
    vec![
        item("Reset", icons::RESET, ComponentCommand::Reset, known),
        menu_separator(),
        item(
            "Remove Component",
            icons::TRASH,
            ComponentCommand::Remove,
            removable,
        ),
        item(
            "Remove with Dependents",
            icons::TRASH,
            ComponentCommand::RemoveWithDependents,
            removable,
        ),
        menu_separator(),
        item("Move Up", icons::UP, ComponentCommand::MoveUp, !first),
        item("Move Down", icons::DOWN, ComponentCommand::MoveDown, !last),
        menu_separator(),
        item("Copy Component", icons::COPY, ComponentCommand::Copy, true),
        item(
            "Paste Component Values",
            icons::PASTE,
            ComponentCommand::Paste,
            pasteable,
        ),
    ]
}

/// One component of an entity: header, menu and property table.
fn component_section(
    state: &EditorState,
    entity: Guid,
    index: usize,
    count: usize,
    component: &ComponentRecord,
) -> Box<dyn voxel_gui::Element<AppMessage>> {
    let schema = state.context.registry.find(&component.kind);
    let target = ComponentTarget {
        entity,
        component: component.id,
    };
    let title = schema.map_or_else(
        || format!("{} (unavailable)", component.kind),
        |schema| schema.label.clone(),
    );
    let body: Box<dyn voxel_gui::Element<AppMessage>> = match schema {
        None => Box::new(unavailable_rows(state, component)),
        Some(_) => {
            let cx = RowContext::new(&state.theme, &state.context, &state.inspector.widgets)
                .section(&title);
            let rows = match state.subsystems.inspector(&component.kind) {
                Some(contribution) => contribution.inspect(&cx, target),
                None => cx.component_rows(target),
            };
            Box::new(property_table(rows))
        }
    };
    let id = component.id;
    let key = format!("component/{}", id.to_text());
    let menu_handle = state
        .inspector
        .widgets
        .menus
        .get(FocusId::named(&format!("menu/{}", id.to_text())));
    let kebab_handle = menu_handle.clone();
    let kebab = icon_button::<AppMessage>(icons::KEBAB)
        .flat()
        .on_click_with(move |event| {
            kebab_handle.borrow_mut().open_at(event.position);
            message(Message::Noop)
        });
    let glyph = component_glyph(schema);
    let header = section(state, &key, &title, true, body)
        .icon(glyph)
        .enable_check(component.enabled, move |on| {
            message(Message::Component {
                target,
                command: if on {
                    ComponentCommand::Enable
                } else {
                    ComponentCommand::Disable
                },
            })
        })
        .trailing(kebab)
        .drag_source(
            ComponentDrag(id),
            Ghost::label(title.clone()).with_icon(glyph),
        )
        .drop_target::<ComponentDrag>(
            |_| true,
            move |dragged, _| {
                message(Message::MoveComponent {
                    entity,
                    from: dragged.0,
                    onto: id,
                })
            },
        );
    Box::new(context_menu(
        menu_handle,
        header,
        component_menu(
            state,
            target,
            component,
            schema,
            index == 0,
            index + 1 == count,
        ),
        message(Message::Noop),
    ))
}

/// The case-insensitive match of a type against the Add Component search.
fn matches_filter(schema: &ComponentSchema, filter: &str) -> bool {
    filter.is_empty()
        || schema.label.to_lowercase().contains(filter)
        || schema.category.to_lowercase().contains(filter)
}

/// The Add Component popup: a search field over the types by category.
fn add_popup(state: &EditorState, record: &EntityRecord) -> Popup<AppMessage> {
    let theme = &state.theme;
    let filter = state
        .inspector
        .add_filter
        .borrow()
        .edit
        .text()
        .to_lowercase();
    let mut list = v_flex::<AppMessage>().gap(1.0);
    let mut rows = 0_usize;
    let mut categories: Vec<&str> = Vec::new();
    for schema in state.context.registry.types() {
        if !categories.contains(&schema.category.as_str()) {
            categories.push(&schema.category);
        }
    }
    for category in categories {
        let members: Vec<&ComponentSchema> = state
            .context
            .registry
            .types()
            .iter()
            .filter(|schema| schema.category == category && matches_filter(schema, &filter))
            .collect();
        if members.is_empty() {
            continue;
        }
        if !category.is_empty() {
            list = list.child(separator_text(category.to_owned()));
            rows += 1;
        }
        for schema in members {
            let allowed = can_add_component(record, schema);
            let mut row = selectable::<AppMessage>(schema.label.clone(), false)
                .icon(component_glyph(Some(schema)))
                .disabled(allowed.is_err())
                .on_click(message(Message::AddComponent(schema.key.clone())));
            if let Err(reason) = &allowed {
                row = row.tooltip(reason);
            }
            list = list.child(row);
            rows += 1;
        }
    }
    let height = (rows as f32 * voxel_gui::row_height(theme)).clamp(24.0, 320.0);
    let search = field::<AppMessage>(
        FocusId::named("inspector.add.filter"),
        state.inspector.add_filter.clone(),
    )
    .placeholder("Search")
    .autofocus()
    .on_change(|_| message(Message::Noop));
    let content = v_flex::<AppMessage>()
        .w(280.0)
        .p(theme.metrics.item_spacing)
        .gap(theme.metrics.item_spacing)
        .child(search)
        .child(scroll_area(state.inspector.add_scroll.clone(), list).h(height));
    Popup::new(Placement::At(Point::ZERO), content)
        .on_dismiss(message(Message::AddMenu(false)))
        .min_width(280.0)
}

/// Every component of an entity, then the Add Component button and any notice.
fn components(
    state: &EditorState,
    record: &EntityRecord,
) -> impl voxel_gui::Element<AppMessage> + use<> {
    let mut column = v_flex::<AppMessage>().gap(state.theme.metrics.item_spacing);
    let count = record.components.len();
    for (index, component) in record.components.iter().enumerate() {
        column = column.child(component_section(state, record.id, index, count, component));
    }
    let open = state.inspector.add_open;
    let add_button = button::<AppMessage>("Add Component")
        .icon(icons::PLUS)
        .w_full()
        .on_click(message(Message::AddMenu(!open)));
    let popup = open.then(|| add_popup(state, record));
    column = column.child(anchored(add_button, Side::Below, popup));
    if !state.inspector.notice.is_empty() {
        column = column.child(warning(state, state.inspector.notice.clone()));
    }
    column
}

/// The prefab of an instance: from an open document of it, else read from
/// disk and kept until the file changes.
fn prefab_of(state: &EditorState, path: &str) -> Result<EntityDocument, String> {
    if path.is_empty() {
        return Err("the prefab is missing".to_owned());
    }
    let full = state.context.assets.root().join(path);
    if let Some(open) = state
        .context
        .documents
        .find(&full)
        .and_then(|index| state.context.documents.at(index))
    {
        return Ok(open.content().clone());
    }
    let stamp = std::fs::metadata(&full)
        .and_then(|meta| meta.modified())
        .ok();
    let mut cache = state.inspector.prefabs.borrow_mut();
    let stale = cache.get(path).is_none_or(|known| known.stamp != stamp);
    if stale {
        let content = load_document(Path::new(&full)).map(|document| document.content().clone());
        cache.insert(path.to_owned(), CachedPrefab { stamp, content });
    }
    cache.get(path).map_or_else(
        || Err("the prefab is missing".to_owned()),
        |known| known.content.clone(),
    )
}

/// The orphaned overrides of an instance with a button to drop each.
fn orphans(
    state: &EditorState,
    instance: &PrefabInstanceRecord,
    source: &EntityDocument,
) -> Vec<Box<dyn voxel_gui::Element<AppMessage>>> {
    let found = orphaned_overrides(instance, source, state.context.registry.schema_set());
    let mut out: Vec<Box<dyn voxel_gui::Element<AppMessage>>> = Vec::new();
    if found.is_empty() {
        return out;
    }
    out.push(Box::new(warning(
        state,
        format!("{} override(s) no longer match the prefab", found.len()),
    )));
    for orphan in found {
        let target = PropertyTarget::Override {
            instance: instance.id,
            entity: orphan.value.entity,
            component: orphan.value.component,
            key: Rc::from(orphan.value.property.as_str()),
        };
        out.push(Box::new(
            h_flex::<AppMessage>()
                .gap(4.0)
                .items_center()
                .child(
                    text(format!("{}: {}", orphan.value.property, orphan.message))
                        .secondary()
                        .truncate(),
                )
                .child(button::<AppMessage>("Remove").on_click(message(Message::Revert(target)))),
        ));
    }
    out
}

/// The override table of one prefab component.
fn override_table(
    state: &EditorState,
    instance: &PrefabInstanceRecord,
    entity: &EntityRecord,
    component: &ComponentRecord,
    schema: &ComponentSchema,
) -> voxel_gui::PropertyTable<AppMessage> {
    let cx = RowContext::new(&state.theme, &state.context, &state.inspector.widgets)
        .for_instance(instance.id)
        .section(&schema.label);
    let target = ComponentTarget {
        entity: entity.id,
        component: component.id,
    };
    let mut rows = Vec::new();
    for property in &schema.properties {
        let Some(authored) = component
            .properties
            .iter()
            .find(|entry| entry.key == property.key)
        else {
            continue;
        };
        let existing = find_override(instance, entity.id, component.id, &property.key)
            .filter(|value| value.value.kind == authored.value.kind);
        let shown = existing.map_or(&authored.value, |value| &value.value);
        let widget = cx.property_widget(&target, property, shown);
        let label = if existing.is_some() {
            format!("* {}", property.label)
        } else {
            property.label.clone()
        };
        if existing.is_some() {
            let revert = icon_button::<AppMessage>(icons::RESET)
                .flat()
                .tooltip("Revert to prefab")
                .on_click(message(Message::Revert(
                    cx.target_of(&target, &property.key),
                )));
            rows.push(property_row(
                label,
                h_flex::<AppMessage>()
                    .gap(2.0)
                    .items_center()
                    .child(div::<AppMessage>().flex_grow(1.0).child(widget))
                    .child(revert),
            ));
        } else {
            rows.push(property_row(label, widget));
        }
    }
    property_table(rows)
}

/// The prefab overrides of an instance: orphans, then the prefab's components
/// with overridden properties marked.
fn overrides(
    state: &EditorState,
    instance: &PrefabInstanceRecord,
) -> impl voxel_gui::Element<AppMessage> + use<> {
    let path = state.context.assets.index().path_for(instance.prefab.asset);
    let path = if path.is_empty() {
        instance.prefab.last_known_path.as_str()
    } else {
        path
    };
    let source = match prefab_of(state, path) {
        Ok(source) => source,
        Err(reason) => {
            return section(
                state,
                "overrides",
                "Prefab Overrides",
                true,
                text(reason).color(state.theme.palette.error).wrap(),
            );
        }
    };
    let mut body = v_flex::<AppMessage>().gap(state.theme.metrics.item_spacing);
    for line in orphans(state, instance, &source) {
        body = body.child(line);
    }
    for entity in &source.entities {
        for component in &entity.components {
            let Some(schema) = state.context.registry.find(&component.kind) else {
                continue;
            };
            let key = format!("override/{}", component.id.to_text());
            let title = format!("{} / {}", entity.name, schema.label);
            body = body.child(section(
                state,
                &key,
                &title,
                false,
                override_table(state, instance, entity, component, schema),
            ));
        }
    }
    section(state, "overrides", "Prefab Overrides", true, body)
}

/// A prefab instance: name, flag, prefab, placement and overrides.
fn instance_view(
    state: &EditorState,
    instance: &PrefabInstanceRecord,
) -> impl voxel_gui::Element<AppMessage> + use<> {
    let cx = RowContext::new(&state.theme, &state.context, &state.inspector.widgets);
    let node = instance.id;
    let name = cx.text(
        &format!("instance/{}/name", node.to_text()),
        &instance.name,
        "",
        move |step| instance_edit(node, "name", step.map(InstanceChange::Name)),
    );
    let active = cx.toggle(instance.active, move |on| {
        instance_edit(node, "active", Step::Changed(InstanceChange::Active(on)))
    });
    let path = state.context.assets.index().path_for(instance.prefab.asset);
    let position = cx.vector(
        &format!("instance/{}/position", node.to_text()),
        instance.transform.origin,
        0.01,
        move |step| instance_edit(node, "position", step.map(InstanceChange::Position)),
    );
    let rotation = cx.vector(
        &format!("instance/{}/rotation", node.to_text()),
        euler_degrees(&instance.transform.basis),
        0.5,
        move |step| instance_edit(node, "rotation", step.map(InstanceChange::Rotation)),
    );
    v_flex::<AppMessage>()
        .gap(state.theme.metrics.item_spacing)
        .child(property_table([
            property_row("Name", name),
            property_row("Active", active),
            cx.readonly("Prefab", path),
            cx.readonly("Id", &node.to_text()),
        ]))
        .child(section(
            state,
            "transform",
            "Transform",
            true,
            property_table([
                property_row("Position", position),
                property_row("Rotation", rotation),
            ]),
        ))
        .child(overrides(state, instance))
}

/// The scene settings of a scene document.
fn settings_view(
    state: &EditorState,
    document: &Document,
) -> voxel_gui::CollapsingHeader<AppMessage> {
    let cx = RowContext::new(&state.theme, &state.context, &state.inspector.widgets);
    let mut body = v_flex::<AppMessage>().gap(state.theme.metrics.item_spacing);
    for (key, title, table) in groups(&cx, document.settings()) {
        body = body.child(section(state, key, title, true, table));
    }
    section(state, "settings", "Scene Settings", false, body)
}

/// The content of the panel for the current document.
fn content(
    state: &EditorState,
    document: &Document,
) -> impl voxel_gui::Element<AppMessage> + use<> {
    let mut column = v_flex::<AppMessage>()
        .p(6.0)
        .gap(state.theme.metrics.item_spacing);
    if document.kind() == voxel_authoring::document::DocumentKind::Scene {
        column = column.child(settings_view(state, document));
    }
    let node = document.selection().primary();
    if let Some(instance) = document.content().find_instance(node) {
        return column.child(instance_view(state, instance));
    }
    let Some(record) = document.content().find_entity(node) else {
        return column.child(text("Nothing selected").disabled());
    };
    column
        .child(identity(state, record))
        .child(entity_transform(state, record))
        .child(components(state, record))
}

/// Builds the inspector panel.
pub fn view(state: &EditorState) -> View {
    let Some(document) = state.context.documents.current() else {
        return Box::new(
            v_flex::<AppMessage>()
                .p(8.0)
                .child(text("No document open").disabled()),
        );
    };
    Box::new(scroll_area(
        state.inspector.scroll.clone(),
        content(state, document),
    ))
}
