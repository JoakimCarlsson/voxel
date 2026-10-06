//! Loading a project's exported game schema into a registry and judging it
//! against the game executable.

use std::path::{Path, PathBuf};

use voxel_document::{
    GameSchema, ProjectSettings, executable_identity, read_game_schema, read_text_file,
};
use voxel_project::{project_binary, project_schema_path};

use super::Registry;

/// Whether a stale or unreadable game schema fails loading or is only reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaPolicy {
    /// A stale or unreadable schema is a failure.
    Require,
    /// A stale or unreadable schema is described and loading goes on.
    Report,
}

/// How the game schema relates to the game executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaStatus {
    /// No schema has been exported.
    Missing,
    /// The schema was exported by the current executable, or the executable is
    /// unknown.
    Fresh,
    /// The schema was exported by another build of the executable.
    Stale,
    /// The schema file could not be read.
    Unreadable,
}

/// What loading found out about the game schema.
#[derive(Clone, Debug)]
pub struct SchemaState {
    /// How the schema relates to the executable.
    pub status: SchemaStatus,
    /// The human-readable state, as the command line prints it.
    pub message: String,
    /// The schema file, empty when the project has no game executable.
    pub path: PathBuf,
    /// The schema that was read, when it could be.
    pub schema: Option<GameSchema>,
}

impl SchemaState {
    /// Whether the schema is older than the executable or unreadable.
    pub fn stale(&self) -> bool {
        matches!(self.status, SchemaStatus::Stale | SchemaStatus::Unreadable)
    }
}

/// A game schema that the policy refuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaFailure {
    /// The machine-readable code: `schema_unreadable` or `schema_stale`.
    pub code: &'static str,
    /// What is wrong.
    pub message: String,
    /// The schema file.
    pub path: PathBuf,
}

/// The state of a schema that is missing.
fn missing_state(path: PathBuf) -> SchemaState {
    SchemaState {
        status: SchemaStatus::Missing,
        message: "No exported game schema".to_owned(),
        path,
        schema: None,
    }
}

/// The state of a schema file that could not be read.
fn unreadable_state(path: PathBuf, problem: &str) -> SchemaState {
    SchemaState {
        status: SchemaStatus::Unreadable,
        message: format!("Could not read the game schema: {problem}"),
        path,
        schema: None,
    }
}

/// The state of a schema that was read, compared with the executable.
fn judged_state(path: PathBuf, schema: GameSchema, binary: &Path) -> SchemaState {
    let identity = executable_identity(binary);
    let stale = !identity.is_empty() && schema.build_id != identity;
    let message = if stale {
        format!(
            "The game schema {} is older than the executable; run voxel project build",
            schema.build_id
        )
    } else {
        format!("Game schema {}", schema.build_id)
    };
    SchemaState {
        status: if stale {
            SchemaStatus::Stale
        } else {
            SchemaStatus::Fresh
        },
        message,
        path,
        schema: Some(schema),
    }
}

/// Reads and judges the game schema of a project.
pub fn read_schema_state(root: &Path, settings: &ProjectSettings) -> SchemaState {
    let path = project_schema_path(root, settings);
    if path.as_os_str().is_empty() || !path.exists() {
        return missing_state(path);
    }
    match read_text_file(&path).and_then(|text| read_game_schema(&text)) {
        Ok(schema) => judged_state(path, schema, &project_binary(root, settings)),
        Err(problem) => unreadable_state(path, &problem),
    }
}

/// A project's registry with the state of its game schema and the failure the
/// policy raised, if any.
#[derive(Clone, Debug)]
pub struct LoadedRegistry {
    /// The built-in types plus the applied game types.
    pub registry: Registry,
    /// What loading found out about the game schema.
    pub state: SchemaState,
    /// Set when the policy refuses the schema state.
    pub failure: Option<SchemaFailure>,
}

/// The failure a schema state raises under [`SchemaPolicy::Require`].
fn required_failure(state: &SchemaState) -> Option<SchemaFailure> {
    let code = match state.status {
        SchemaStatus::Unreadable => "schema_unreadable",
        SchemaStatus::Stale => "schema_stale",
        SchemaStatus::Missing | SchemaStatus::Fresh => return None,
    };
    Some(SchemaFailure {
        code,
        message: state.message.clone(),
        path: state.path.clone(),
    })
}

/// Builds the registry of a project: the built-in types plus the game types of
/// its exported schema.
///
/// A stale schema is applied only under [`SchemaPolicy::Report`]; under
/// [`SchemaPolicy::Require`] it is not applied and the result carries a
/// failure, as it does for an unreadable one.
pub fn load_registry(
    root: &Path,
    settings: &ProjectSettings,
    policy: SchemaPolicy,
) -> LoadedRegistry {
    let mut registry = Registry::builtin();
    let state = read_schema_state(root, settings);
    if let Some(schema) = &state.schema
        && (!state.stale() || policy == SchemaPolicy::Report)
    {
        registry.apply_game_schema(schema);
    }
    let failure = match policy {
        SchemaPolicy::Require => required_failure(&state),
        SchemaPolicy::Report => None,
    };
    LoadedRegistry {
        registry,
        state,
        failure,
    }
}
