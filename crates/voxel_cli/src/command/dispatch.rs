//! Parsing a command line, resolving it to a command and running it.

use std::path::Path;

use super::context::{Context, Listener, Options, read_environment};
use super::spec::{CommandSpec, Invocation, OptionSpec};
use super::table::{commands_for, find_command, global_options};
use crate::ops::help::show_help;
use crate::ops::lock::ProjectLock;
use crate::output::{ExitCode, Failure, Format, OpResult, failed};

/// The outcome of one command line together with the options it ran under.
pub struct Execution {
    /// The result of the command.
    pub result: OpResult,
    /// The effective options.
    pub options: Options,
}

/// A command table entry matched to a token list, or the failure that prevented
/// the match.
pub struct Resolved {
    /// The matched command.
    pub command: Option<&'static CommandSpec>,
    /// The arguments and options parsed so far.
    pub call: Invocation,
    /// The usage failure, when parsing stopped.
    pub failure: Option<Failure>,
}

/// Finds an option by name among a command's options and the global options.
fn find_option<'a>(command: Option<&'a CommandSpec>, name: &str) -> Option<&'a OptionSpec> {
    command
        .and_then(|command| command.options.iter().find(|option| option.name == name))
        .or_else(|| global_options().iter().find(|option| option.name == name))
}

/// Lists a noun's verbs separated by commas.
fn known_verbs(noun: &str) -> String {
    commands_for(noun)
        .into_iter()
        .filter(|entry| !entry.verb.is_empty())
        .map(|entry| entry.verb.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Splits tokens into positional arguments and validated options, stopping at
/// the first usage failure.
fn read_options(
    command: &CommandSpec,
    tokens: &[String],
    call: &mut Invocation,
) -> Option<Failure> {
    let mut index = 0;
    while index < tokens.len() {
        let token = &tokens[index];
        index += 1;
        let Some(body) = token.strip_prefix("--") else {
            call.arguments.push(token.clone());
            continue;
        };
        let (name, inline_value) = match body.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (body, None),
        };
        let Some(option) = find_option(Some(command), name) else {
            return Some(Failure::new(
                ExitCode::Usage,
                "unknown_option",
                format!("{} has no option --{name}", command.name()),
            ));
        };
        if option.flag {
            call.named
                .push((name.to_owned(), inline_value.unwrap_or("true").to_owned()));
            continue;
        }
        let value = match inline_value {
            Some(value) => value.to_owned(),
            None => {
                let Some(next) = tokens.get(index) else {
                    return Some(Failure::new(
                        ExitCode::Usage,
                        "missing_option_value",
                        format!("--{name} needs a value"),
                    ));
                };
                index += 1;
                next.clone()
            }
        };
        if !option.options.is_empty() && !option.options.contains(&value) {
            return Some(Failure::new(
                ExitCode::Usage,
                "bad_option_value",
                format!("--{name} takes one of {}", option.options.join(", ")),
            ));
        }
        call.named.push((name.to_owned(), value));
    }
    None
}

/// Checks the positional argument count against the command's specification.
fn check_arity(command: &CommandSpec, call: &Invocation) -> Option<Failure> {
    let required = command
        .arguments
        .iter()
        .filter(|argument| argument.required)
        .count();
    let variadic = command.arguments.iter().any(|argument| argument.variadic);
    if call.count() < required {
        return Some(Failure::new(
            ExitCode::Usage,
            "missing_argument",
            format!(
                "{} needs {}",
                command.name(),
                command.arguments[call.count()].name
            ),
        ));
    }
    if !variadic && call.count() > command.arguments.len() {
        return Some(Failure::new(
            ExitCode::Usage,
            "too_many_arguments",
            format!(
                "{} takes {} argument(s)",
                command.name(),
                command.arguments.len()
            ),
        ));
    }
    None
}

/// Fills the options from the environment and the global flags of a call.
fn apply_global_options(options: &mut Options, call: &Invocation, interactive: bool) {
    let environment = read_environment();
    options.format = if interactive {
        Format::Human
    } else {
        Format::Tsv
    };
    if let Some(format) = Format::from_key(&environment.format) {
        options.format = format;
    }
    if let Some(chosen) = call.option("format")
        && let Some(format) = Format::from_key(chosen)
    {
        options.format = format;
        options.format_chosen = true;
    }
    options.dry_run = call.flag("dry-run");
    options.attach = call.flag("attach");
    options.color = !call.flag("no-color") && environment.no_color.is_empty() && interactive;
    options.session = call.option_or("session", &environment.session);
}

/// Matches tokens to a command and parses its arguments and options.
pub fn resolve_command(tokens: &[String]) -> Resolved {
    let mut resolved = Resolved {
        command: None,
        call: Invocation::default(),
        failure: None,
    };
    let Some(noun) = tokens.first() else {
        resolved.failure = Some(Failure::new(
            ExitCode::Usage,
            "no_command",
            "Name a command; voxel help lists them",
        ));
        return resolved;
    };
    let mut first_argument = 1;
    resolved.command = find_command(noun, "");
    if resolved.command.is_none() {
        if tokens.len() > 1 && !tokens[1].starts_with('-') {
            resolved.command = find_command(noun, &tokens[1]);
            first_argument = 2;
        }
        if resolved.command.is_none() {
            let verbs = known_verbs(noun);
            let message = if verbs.is_empty() {
                format!("There is no command {noun}; voxel help lists them")
            } else {
                format!("{noun} takes one of {verbs}")
            };
            resolved.failure = Some(Failure::new(ExitCode::Usage, "unknown_command", message));
            return resolved;
        }
    }
    if let Some(command) = resolved.command {
        resolved.failure = read_options(command, &tokens[first_argument..], &mut resolved.call);
    }
    resolved
}

/// Runs one command line against an existing context.
pub fn run_line(context: &mut Context, tokens: &[String]) -> OpResult {
    let resolved = resolve_command(tokens);
    if let Some(failure) = resolved.failure {
        return failure.into();
    }
    let Some(command) = resolved.command else {
        return failed(
            ExitCode::Usage,
            "no_command",
            "Name a command; voxel help lists them",
        );
    };
    if command.noun == "apply" {
        return failed(
            ExitCode::Usage,
            "nested_apply",
            "A batch cannot contain apply",
        );
    }
    if let Some(problem) = check_arity(command, &resolved.call) {
        return problem.into();
    }
    (command.run)(context, &resolved.call)
}

/// Opens the project and attaches to the editor when the command asks for it;
/// the failure ends the run.
fn prepare(context: &mut Context, command: &CommandSpec, options: &Options) -> Option<Failure> {
    if !command.needs_project {
        return None;
    }
    if let Some(problem) = context.open(command.schema) {
        return Some(problem);
    }
    if options.attach {
        return context.attach();
    }
    None
}

/// Runs a complete command line: global options, environment, project opening,
/// session attachment and the command.
pub fn execute(
    arguments: &[String],
    working_directory: &Path,
    interactive: bool,
    listener: Option<Listener>,
) -> Execution {
    let mut options = Options {
        format: if interactive {
            Format::Human
        } else {
            Format::Tsv
        },
        ..Options::default()
    };
    let mut tokens: Vec<String> = arguments.to_vec();
    if tokens.is_empty() {
        tokens.push("help".to_owned());
    }
    if tokens[0] == "--help" || tokens[0] == "-h" {
        tokens[0] = "help".to_owned();
    }
    if tokens[0] == "--version" || tokens[0] == "-v" {
        tokens[0] = "version".to_owned();
    }
    if tokens[0].starts_with('-') {
        return Execution {
            result: failed(
                ExitCode::Usage,
                "no_command",
                "Name a command; voxel help lists them",
            ),
            options,
        };
    }

    let resolved = resolve_command(&tokens);
    apply_global_options(&mut options, &resolved.call, interactive);
    if let Some(failure) = resolved.failure {
        return Execution {
            result: failure.into(),
            options,
        };
    }
    let Some(command) = resolved.command else {
        return Execution {
            result: failed(
                ExitCode::Usage,
                "no_command",
                "Name a command; voxel help lists them",
            ),
            options,
        };
    };

    if resolved.call.flag("help") {
        let mut help_call = Invocation::default();
        help_call.arguments.push(command.noun.clone());
        if !command.verb.is_empty() {
            help_call.arguments.push(command.verb.clone());
        }
        let mut help_context = Context::new(working_directory.to_path_buf(), options.clone());
        let result = show_help(&mut help_context, &help_call);
        return Execution { result, options };
    }

    if let Some(problem) = check_arity(command, &resolved.call) {
        return Execution {
            result: problem.into(),
            options,
        };
    }

    let mut context = Context::new(working_directory.to_path_buf(), options.clone());
    if listener.is_some() {
        context.set_listener(listener);
    }
    if let Some(problem) = prepare(&mut context, command, &options) {
        return Execution {
            result: problem.into(),
            options,
        };
    }
    let mut lock = ProjectLock::default();
    if command.mutating
        && command.needs_project
        && !options.dry_run
        && !options.attach
        && let Some(problem) = lock.acquire(context.root())
    {
        return Execution {
            result: problem.into(),
            options,
        };
    }
    let result = (command.run)(&mut context, &resolved.call);
    Execution { result, options }
}
