//! The command table.
//!
//! Every group of commands lives in a module under `ops` that exports
//! `commands()`. Adding a group is one line in [`collected`]. The order the
//! table is listed in, which `voxel help` prints, is fixed by [`ORDER`], so a
//! group never decides where its commands appear.

use std::sync::OnceLock;

use super::spec::{
    ArgumentType, CommandSpec, OptionSpec, choice_option, flag_option, value_option,
};
use crate::ops;

/// Every command as `(noun, verb)` in the order the table lists them. A command
/// absent from this list is listed after the others in the order its group gave.
const ORDER: &[(&str, &str)] = &[
    ("help", ""),
    ("version", ""),
    ("env", ""),
    ("doctor", ""),
    ("project", "init"),
    ("project", "info"),
    ("scene", "new"),
    ("ui", "new"),
    ("scene", "tree"),
    ("scene", "show"),
    ("scene", "validate"),
    ("scene", "settings"),
    ("prefab", "new"),
    ("prefab", "apply"),
    ("prefab", "unpack"),
    ("entity", "create"),
    ("entity", "delete"),
    ("entity", "rename"),
    ("entity", "reparent"),
    ("entity", "reorder"),
    ("entity", "show"),
    ("entity", "transform"),
    ("component", "types"),
    ("component", "list"),
    ("component", "add"),
    ("component", "remove"),
    ("component", "set"),
    ("component", "reset"),
    ("instance", "override"),
    ("instance", "revert"),
    ("asset", "list"),
    ("asset", "find"),
    ("asset", "show"),
    ("asset", "reimport"),
    ("asset", "move"),
    ("asset", "remove"),
    ("asset", "folder"),
    ("particles", "new"),
    ("particles", "show"),
    ("particles", "set"),
    ("anim", "new"),
    ("anim", "show"),
    ("anim", "set"),
    ("anim", "track-add"),
    ("anim", "track-remove"),
    ("anim", "key-set"),
    ("anim", "key-remove"),
    ("anim", "marker-set"),
    ("anim", "marker-remove"),
    ("apply", ""),
    ("behavior", "new"),
    ("behavior", "recipes"),
    ("diff", ""),
    ("status", ""),
    ("conflicts", ""),
    ("project", "build"),
    ("project", "publish"),
    ("schema", "export"),
    ("schema", "show"),
    ("schema", "diff"),
    ("open", ""),
    ("run", ""),
    ("render", ""),
    ("profile", "capture"),
    ("profile", "summary"),
    ("profile", "startup"),
    ("profile", "counters"),
    ("profile", "compare"),
    ("profile", "trace"),
    ("test", ""),
    ("session", "list"),
    ("session", "attach"),
    ("session", "status"),
    ("undo", ""),
    ("redo", ""),
    ("history", ""),
    ("validate", ""),
];

/// The commands of every group, in no particular order. Add a group here.
fn collected() -> Vec<CommandSpec> {
    [
        ops::help::commands(),
        ops::diagnostics::commands(),
        ops::project::commands(),
        ops::asset::commands(),
        ops::launch::commands(),
        ops::profile::commands(),
        ops::session::commands(),
        ops::animation::commands(),
        ops::particles::commands(),
        ops::apply::commands(),
        ops::entity::commands(),
        ops::component::commands(),
        ops::prefab::commands(),
        ops::scene::commands(),
        ops::settings::commands(),
        ops::validate::commands(),
        ops::diff::commands(),
        ops::revision::commands(),
    ]
    .concat()
}

/// Builds the table: the groups' commands in the order of [`ORDER`].
fn build_table() -> Vec<CommandSpec> {
    let mut table = collected();
    table.sort_by_key(|command| {
        ORDER
            .iter()
            .position(|(noun, verb)| *noun == command.noun && *verb == command.verb)
            .unwrap_or(ORDER.len())
    });
    table
}

/// Builds the options accepted by every command.
fn build_global_options() -> Vec<OptionSpec> {
    let mut format = choice_option(
        "format",
        "human on a terminal, tsv when piped",
        &["human", "json", "ndjson", "tsv"],
    );
    format.default_value = "human".to_owned();
    vec![
        format,
        flag_option(
            "dry-run",
            "Print the commands that would be applied, and apply none",
        ),
        flag_option("attach", "Forward the command to a running editor"),
        value_option("session", ArgumentType::String, "The session to attach to"),
        flag_option("no-color", "Never colour the output"),
        flag_option("help", "Print this command's arguments"),
    ]
}

/// Every command.
pub fn command_table() -> &'static [CommandSpec] {
    static TABLE: OnceLock<Vec<CommandSpec>> = OnceLock::new();
    TABLE.get_or_init(build_table)
}

/// Finds a command by noun and verb.
pub fn find_command(noun: &str, verb: &str) -> Option<&'static CommandSpec> {
    command_table()
        .iter()
        .find(|entry| entry.noun == noun && entry.verb == verb)
}

/// Lists the commands of one noun in table order.
pub fn commands_for(noun: &str) -> Vec<&'static CommandSpec> {
    command_table()
        .iter()
        .filter(|entry| entry.noun == noun)
        .collect()
}

/// The options accepted by every command.
pub fn global_options() -> &'static [OptionSpec] {
    static OPTIONS: OnceLock<Vec<OptionSpec>> = OnceLock::new();
    OPTIONS.get_or_init(build_global_options)
}
