//! The command table, its parser, help and dispatch, the addresses commands take
//! and the context they run in.

pub mod address;
pub mod context;
pub mod dispatch;
pub mod paths;
pub mod spec;
pub mod table;
pub mod workspace;

pub use address::{Address, Located, format_address, parse_address, resolve_document};
pub use context::{
    Context, DocumentHandle, Environment, Listener, Options, SchemaPolicy, Workbench,
    find_project_root, is_project, read_environment,
};
pub use dispatch::{Execution, Resolved, execute, resolve_command, run_line};
pub use spec::{
    ArgumentSpec, ArgumentType, CommandSpec, Invocation, OptionSpec, Run, choice_option,
    flag_option, many, optional_argument, required, value_option,
};
pub use table::{command_table, commands_for, find_command, global_options};
pub use workspace::{
    AssetFile, AssetKindCheck, OpenDocument, dry_run, locate_asset_file, node_or_default,
    resolve_node, saved,
};
