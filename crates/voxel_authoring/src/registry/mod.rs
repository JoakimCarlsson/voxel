//! The component registry documents and commands are validated against: the
//! engine's built-in types plus the types of the project's exported game
//! schema, and the state of that schema against the game executable.

mod load;

pub use load::{
    LoadedRegistry, SchemaFailure, SchemaPolicy, SchemaState, SchemaStatus, load_registry,
    read_schema_state,
};

use voxel_document::builtin_schema::{USER_INTERFACE_CATEGORY, is_ui_container};
use voxel_document::{ComponentSchema, ComponentSource, GameSchema, SchemaSet};

/// The registered component types in registration order, with the source of
/// each.
#[derive(Clone, Debug)]
pub struct Registry {
    /// The registered types.
    set: SchemaSet,
}

impl Default for Registry {
    /// A registry holding the engine's built-in types.
    fn default() -> Self {
        Self::builtin()
    }
}

impl Registry {
    /// A registry holding no types.
    pub fn empty() -> Self {
        Self {
            set: SchemaSet::default(),
        }
    }

    /// A registry holding the engine's built-in types.
    pub fn builtin() -> Self {
        Self {
            set: SchemaSet::builtin(),
        }
    }

    /// Registers a type, replacing the description of a type with the same key
    /// in place.
    pub fn add(&mut self, schema: ComponentSchema) {
        match self
            .set
            .types
            .iter_mut()
            .find(|existing| existing.key == schema.key)
        {
            Some(existing) => *existing = schema,
            None => self.set.types.push(schema),
        }
    }

    /// The description of a type.
    pub fn find(&self, key: &str) -> Option<&ComponentSchema> {
        self.set.find(key)
    }

    /// Every registered type in registration order.
    pub fn types(&self) -> &[ComponentSchema] {
        &self.set.types
    }

    /// The registered types as the set documents are validated against.
    pub fn schema_set(&self) -> &SchemaSet {
        &self.set
    }

    /// Removes every type from a source.
    pub fn remove_source(&mut self, source: ComponentSource) {
        self.set.types.retain(|schema| schema.source != source);
    }

    /// Replaces the registry's game types with those of a schema.
    pub fn apply_game_schema(&mut self, schema: &GameSchema) {
        self.remove_source(ComponentSource::Game);
        for entry in &schema.types {
            self.add(entry.clone());
        }
    }

    /// A short digest of the registered types that changes when any schema
    /// changes.
    pub fn fingerprint(&self) -> String {
        self.set.fingerprint()
    }

    /// Whether a type belongs to the user interface.
    pub fn is_ui_component(&self, key: &str) -> bool {
        self.find(key)
            .is_some_and(|schema| schema.category == USER_INTERFACE_CATEGORY)
    }

    /// Whether a type is an interface container.
    pub fn is_ui_container(&self, key: &str) -> bool {
        is_ui_container(key)
    }
}
