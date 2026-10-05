//! The `help`, `version` and `env` commands.

use crate::command::paths::generic;
use crate::command::{
    ArgumentSpec, ArgumentType, CommandSpec, Context, Invocation, OptionSpec, command_table,
    commands_for, find_command, global_options, many, read_environment,
};
use crate::output::{ExitCode, OpResult, Value, failed, fields, rows};

/// The commands of the discovery group: `help`, `version` and `env`.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "help",
            "",
            "The command table, its arguments and their types",
            show_help,
        )
        .without_project()
        .with_arguments(vec![many(
            "command",
            ArgumentType::String,
            "A command name, such as \"scene tree\"",
        )]),
        CommandSpec::new("version", "", "The version of this build", show_version)
            .without_project(),
        CommandSpec::new(
            "env",
            "",
            "The environment this command reads",
            show_environment,
        )
        .without_project(),
    ]
}

/// Describes an argument as an object for the help listing.
fn describe_argument(argument: &ArgumentSpec) -> Value {
    let mut out = Value::object();
    out.set("name", argument.name.as_str());
    out.set("type", argument.kind.key());
    out.set("required", argument.required);
    out.set("variadic", argument.variadic);
    out.set("description", argument.description.as_str());
    out
}

/// Describes an option as an object for the help listing.
fn describe_option(option: &OptionSpec) -> Value {
    let mut out = Value::object();
    out.set("name", format!("--{}", option.name));
    out.set("type", option.kind.key());
    out.set("flag", option.flag);
    out.set("default", option.default_value.as_str());
    out.set("description", option.description.as_str());
    if !option.options.is_empty() {
        let mut accepted = Value::array();
        for entry in &option.options {
            accepted.push(Value::text(entry.as_str()));
        }
        out.set("accepts", accepted);
    }
    out
}

/// Describes a command with its arguments and options for the help listing.
fn describe_command(command: &CommandSpec) -> Value {
    let mut out = Value::object();
    out.set("command", command.name());
    out.set("summary", command.summary.as_str());
    out.set("mutating", command.mutating);
    let mut arguments = Value::array();
    for argument in &command.arguments {
        arguments.push(describe_argument(argument));
    }
    out.set("arguments", arguments);
    let mut options = Value::array();
    for option in &command.options {
        options.push(describe_option(option));
    }
    out.set("options", options);
    out
}

/// The command table, its arguments and their types.
pub fn show_help(_context: &mut Context, call: &Invocation) -> OpResult {
    if call.count() == 0 {
        let mut out = Value::array();
        for command in command_table() {
            out.push(describe_command(command));
        }
        let mut globals = Value::array();
        for option in global_options() {
            globals.push(describe_option(option));
        }
        let mut row = Value::object();
        row.set("command", "(global options)");
        row.set("summary", "Accepted by every command");
        row.set("mutating", false);
        row.set("arguments", Value::array());
        row.set("options", globals);
        out.push(row);
        return rows(out);
    }
    let noun = call.argument(0);
    let verb = call.argument(1);
    let command = find_command(noun, verb);
    if command.is_none() && verb.is_empty() {
        let family = commands_for(noun);
        if !family.is_empty() {
            let mut out = Value::array();
            for entry in family {
                out.push(describe_command(entry));
            }
            return rows(out);
        }
    }
    match command {
        Some(command) => fields(describe_command(command)),
        None => failed(
            ExitCode::Usage,
            "unknown_command",
            format!(
                "There is no command {noun}{}",
                if verb.is_empty() {
                    String::new()
                } else {
                    format!(" {verb}")
                }
            ),
        ),
    }
}

/// The version of this build.
fn show_version(_context: &mut Context, _call: &Invocation) -> OpResult {
    let mut out = Value::object();
    out.set("version", env!("CARGO_PKG_VERSION"));
    out.set("commands", Value::count(command_table().len()));
    fields(out)
}

/// The environment this command reads.
fn show_environment(context: &mut Context, _call: &Invocation) -> OpResult {
    let environment = read_environment();
    let mut out = Value::object();
    out.set("VOXEL_PROJECT", environment.project);
    out.set("VOXEL_FORMAT", environment.format);
    out.set("VOXEL_SESSION", environment.session);
    out.set("VOXEL_NO_COLOR", environment.no_color);
    out.set("working_directory", generic(context.working_directory()));
    out.set("format", context.options().format.key());
    fields(out)
}
