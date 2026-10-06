//! Undoable edits of a document's state.

use voxel_document::{EntityRecord, Guid, PrefabInstanceRecord, SceneSettings};

use crate::document::kind::DocumentChange;
use crate::document::state::DocumentState;

/// Replaces one entity record with a new value.
#[derive(Clone, Debug)]
pub struct SetEntityCommand {
    /// The record undo restores.
    before: EntityRecord,
    /// The record redo applies.
    after: EntityRecord,
    /// The undo menu label.
    name: String,
    /// The invalidation the edit causes.
    change: DocumentChange,
}

/// Replaces one prefab instance record with a new value.
#[derive(Clone, Debug)]
pub struct SetInstanceCommand {
    /// The instance undo restores.
    before: PrefabInstanceRecord,
    /// The instance redo applies.
    after: PrefabInstanceRecord,
    /// The undo menu label.
    name: String,
    /// The invalidation the edit causes.
    change: DocumentChange,
}

/// Replaces the whole document state, as one structural edit.
#[derive(Clone, Debug)]
pub struct ReplaceStateCommand {
    /// The state redo installs.
    after: DocumentState,
    /// The state captured by the first redo.
    before: DocumentState,
    /// The undo menu label.
    name: String,
    /// The node to focus after the edit.
    focus: Guid,
}

/// Replaces the scene settings.
#[derive(Clone, Debug)]
pub struct SetSettingsCommand {
    /// The settings redo installs.
    after: SceneSettings,
    /// The settings captured by the first redo.
    before: SceneSettings,
    /// The undo menu label.
    name: String,
}

/// An undoable edit of a [`DocumentState`], owned by a history.
#[derive(Clone, Debug)]
pub enum Command {
    /// Replaces one entity record.
    SetEntity(Box<SetEntityCommand>),
    /// Replaces one prefab instance record.
    SetInstance(Box<SetInstanceCommand>),
    /// Replaces the whole state.
    ReplaceState(Box<ReplaceStateCommand>),
    /// Replaces the scene settings.
    SetSettings(Box<SetSettingsCommand>),
}

/// Writes a record over the entity with the same identity, if there is one.
fn replace_entity(state: &mut DocumentState, value: &EntityRecord) {
    if let Some(entity) = state
        .content
        .entities
        .iter_mut()
        .find(|entity| entity.id == value.id)
    {
        entity.clone_from(value);
    }
}

/// Writes a record over the instance with the same identity, if there is one.
fn replace_instance(state: &mut DocumentState, value: &PrefabInstanceRecord) {
    if let Some(instance) = state
        .content
        .instances
        .iter_mut()
        .find(|instance| instance.id == value.id)
    {
        instance.clone_from(value);
    }
}

impl Command {
    /// Captures an entity record before and after the edit.
    pub fn set_entity(
        before: EntityRecord,
        after: EntityRecord,
        name: impl Into<String>,
        change: DocumentChange,
    ) -> Self {
        Self::SetEntity(Box::new(SetEntityCommand {
            before,
            after,
            name: name.into(),
            change,
        }))
    }

    /// Captures a prefab instance before and after the edit.
    pub fn set_instance(
        before: PrefabInstanceRecord,
        after: PrefabInstanceRecord,
        name: impl Into<String>,
        change: DocumentChange,
    ) -> Self {
        Self::SetInstance(Box::new(SetInstanceCommand {
            before,
            after,
            name: name.into(),
            change,
        }))
    }

    /// Captures the state to install and the node to focus afterwards.
    pub fn replace_state(after: DocumentState, name: impl Into<String>, focus: Guid) -> Self {
        Self::ReplaceState(Box::new(ReplaceStateCommand {
            after,
            before: DocumentState::default(),
            name: name.into(),
            focus,
        }))
    }

    /// Captures the scene settings to install.
    pub fn set_settings(after: SceneSettings, name: impl Into<String>) -> Self {
        Self::SetSettings(Box::new(SetSettingsCommand {
            after,
            before: SceneSettings::default(),
            name: name.into(),
        }))
    }

    /// The label shown for this edit in undo and redo menus.
    pub fn name(&self) -> &str {
        match self {
            Self::SetEntity(command) => &command.name,
            Self::SetInstance(command) => &command.name,
            Self::ReplaceState(command) => &command.name,
            Self::SetSettings(command) => &command.name,
        }
    }

    /// How much of the realized scene this edit invalidates.
    pub fn change(&self) -> DocumentChange {
        match self {
            Self::SetEntity(command) => command.change,
            Self::SetInstance(command) => command.change,
            Self::ReplaceState(_) | Self::SetSettings(_) => DocumentChange::Structure,
        }
    }

    /// The node to focus after the edit, or an unset identifier.
    pub fn touched(&self) -> Guid {
        match self {
            Self::SetEntity(command) => command.after.id,
            Self::SetInstance(command) => command.after.id,
            Self::ReplaceState(command) => command.focus,
            Self::SetSettings(_) => Guid::NONE,
        }
    }

    /// Applies the edit; the first call captures whatever undo needs.
    pub fn redo(&mut self, state: &mut DocumentState) {
        match self {
            Self::SetEntity(command) => replace_entity(state, &command.after),
            Self::SetInstance(command) => replace_instance(state, &command.after),
            Self::ReplaceState(command) => {
                command.before = state.clone();
                *state = command.after.clone();
            }
            Self::SetSettings(command) => {
                command.before = state.settings.clone();
                state.settings = command.after.clone();
            }
        }
    }

    /// Reverts the edit applied by [`Command::redo`].
    pub fn undo(&mut self, state: &mut DocumentState) {
        match self {
            Self::SetEntity(command) => replace_entity(state, &command.before),
            Self::SetInstance(command) => replace_instance(state, &command.before),
            Self::ReplaceState(command) => *state = command.before.clone(),
            Self::SetSettings(command) => state.settings = command.before.clone(),
        }
    }
}
