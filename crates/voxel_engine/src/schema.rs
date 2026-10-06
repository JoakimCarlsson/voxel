//! The export of a game's component types, which the editor reads to learn them
//! without loading game code.

use std::path::Path;

use voxel_document::{
    ComponentSource, GameSchema, executable_identity, replace_file, write_game_schema,
};

use crate::error::{EngineError, EngineResult};
use crate::registry::ComponentRegistry;

/// The command line option that asks a game executable to write its schema and
/// exit.
pub const EXPORT_SCHEMA_OPTION: &str = "--voxel-export-schema";

/// Captures the game types of a registry.
pub fn export_game_schema(registry: &ComponentRegistry, build_id: String) -> GameSchema {
    GameSchema {
        build_id,
        fingerprint: registry.fingerprint(),
        types: registry
            .schemas()
            .types()
            .iter()
            .filter(|schema| schema.source == ComponentSource::Game)
            .cloned()
            .collect(),
        ..GameSchema::default()
    }
}

/// Writes a schema to a file, replacing it atomically.
///
/// # Errors
///
/// When the file cannot be written.
pub fn save_game_schema(schema: &GameSchema, path: &Path) -> EngineResult {
    replace_file(path, write_game_schema(schema).as_bytes(), None).map_err(EngineError::from)
}

/// The value of an option on the command line, after the program name; empty
/// when the option is absent or ends the line.
fn option_value<'a>(arguments: &'a [String], name: &str) -> &'a str {
    arguments
        .windows(2)
        .skip(1)
        .find(|pair| pair[0] == name)
        .map_or("", |pair| pair[1].as_str())
}

/// Writes the game schema when the command line asks for it with
/// [`EXPORT_SCHEMA_OPTION`], identifying the build by the executable named by
/// the first argument. Returns whether it did, in which case the program is to
/// exit without starting the game.
///
/// # Errors
///
/// When the schema cannot be written.
pub fn export_schema_if_requested(
    registry: &ComponentRegistry,
    arguments: &[String],
) -> EngineResult<bool> {
    let destination = option_value(arguments, EXPORT_SCHEMA_OPTION);
    if destination.is_empty() {
        return Ok(false);
    }
    let build_id = arguments
        .first()
        .map(|program| executable_identity(Path::new(program)))
        .unwrap_or_default();
    save_game_schema(
        &export_game_schema(registry, build_id),
        Path::new(destination),
    )?;
    Ok(true)
}
