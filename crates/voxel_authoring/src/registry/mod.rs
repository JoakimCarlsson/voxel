//! The component registry documents and commands are validated against: the
//! engine's built-in types plus the types of the project's exported game
//! schema, and the state of that schema against the game executable.

mod load;

pub use load::{
    LoadedRegistry, SchemaFailure, SchemaPolicy, SchemaState, SchemaStatus, load_registry,
    read_schema_state,
};

pub use voxel_document::Registry;
