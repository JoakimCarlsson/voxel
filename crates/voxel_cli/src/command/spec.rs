//! The description of a command: its name, arguments, options and the function
//! that runs it, and the parsed call it runs with.

use super::context::{Context, SchemaPolicy};
use crate::output::OpResult;

/// The kind of value an argument or option takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentType {
    /// Free text.
    String,
    /// A file system path.
    Path,
    /// An identity.
    Guid,
    /// A document, optionally with an entity.
    Address,
    /// A whole number.
    Integer,
    /// A number.
    Number,
    /// A boolean.
    Boolean,
    /// One of a fixed set.
    Enum,
    /// A `key=value` pair.
    Assignment,
}

impl ArgumentType {
    /// The name of the type as shown in help and schemas.
    pub const fn key(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Path => "path",
            Self::Guid => "guid",
            Self::Address => "address",
            Self::Integer => "integer",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Enum => "enum",
            Self::Assignment => "assignment",
        }
    }
}

/// The description of one positional argument of a command.
#[derive(Clone, Debug)]
pub struct ArgumentSpec {
    /// The name shown in help and in the missing-argument message.
    pub name: String,
    /// The value type.
    pub kind: ArgumentType,
    /// The help text.
    pub description: String,
    /// Whether the command refuses to run without it.
    pub required: bool,
    /// Whether it may repeat.
    pub variadic: bool,
}

/// The description of one named option of a command.
#[derive(Clone, Debug)]
pub struct OptionSpec {
    /// The name without dashes.
    pub name: String,
    /// The value type.
    pub kind: ArgumentType,
    /// The help text.
    pub description: String,
    /// The value used when the option is absent, shown in help.
    pub default_value: String,
    /// The accepted values when the option takes one of a fixed set.
    pub options: Vec<String>,
    /// Whether the option takes no value.
    pub flag: bool,
}

/// The parsed arguments and options of one command call.
#[derive(Clone, Debug, Default)]
pub struct Invocation {
    /// The positional arguments in order.
    pub arguments: Vec<String>,
    /// The options in the order given, with `true` for a flag without a value.
    pub named: Vec<(String, String)>,
}

impl Invocation {
    /// A positional argument, or an empty string when out of range.
    pub fn argument(&self, index: usize) -> &str {
        self.arguments.get(index).map_or("", String::as_str)
    }

    /// The number of positional arguments.
    pub fn count(&self) -> usize {
        self.arguments.len()
    }

    /// An option's value, or `None` when the option was not given.
    pub fn option(&self, name: &str) -> Option<&str> {
        self.named
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Whether a flag option was given and not set to `false`.
    pub fn flag(&self, name: &str) -> bool {
        self.option(name).is_some_and(|value| value != "false")
    }

    /// An option's value, or the fallback when the option was not given.
    pub fn option_or(&self, name: &str, fallback: &str) -> String {
        self.option(name).unwrap_or(fallback).to_owned()
    }
}

/// The function that executes a command.
pub type Run = fn(&mut Context, &Invocation) -> OpResult;

/// One entry of the command table: its name, arguments, options and
/// implementation.
#[derive(Clone, Debug)]
pub struct CommandSpec {
    /// The command group, or the whole name of a command without verbs.
    pub noun: String,
    /// The action within the group, empty for a command without verbs.
    pub verb: String,
    /// The one-line description.
    pub summary: String,
    /// Whether the command changes the project.
    pub mutating: bool,
    /// Whether the command opens a project before it runs.
    pub needs_project: bool,
    /// Whether the command streams progress events.
    pub streams: bool,
    /// The positional arguments.
    pub arguments: Vec<ArgumentSpec>,
    /// The named options.
    pub options: Vec<OptionSpec>,
    /// The implementation.
    pub run: Run,
    /// Whether a stale game schema fails opening the project or is reported.
    pub schema: SchemaPolicy,
}

impl CommandSpec {
    /// Starts a command that needs a project, changes nothing and requires the
    /// game schema to be current.
    pub fn new(noun: &str, verb: &str, summary: &str, run: Run) -> Self {
        Self {
            noun: noun.to_owned(),
            verb: verb.to_owned(),
            summary: summary.to_owned(),
            mutating: false,
            needs_project: true,
            streams: false,
            arguments: Vec::new(),
            options: Vec::new(),
            run,
            schema: SchemaPolicy::Require,
        }
    }

    /// The full name, noun and verb.
    pub fn name(&self) -> String {
        if self.verb.is_empty() {
            self.noun.clone()
        } else {
            format!("{} {}", self.noun, self.verb)
        }
    }

    /// Marks the command as changing the project.
    pub const fn mutating(mut self) -> Self {
        self.mutating = true;
        self
    }

    /// Marks the command as running without a project.
    pub const fn without_project(mut self) -> Self {
        self.needs_project = false;
        self
    }

    /// Marks the command as streaming progress events.
    pub const fn streaming(mut self) -> Self {
        self.streams = true;
        self
    }

    /// Lets the command run against a stale game schema and report it.
    pub const fn reporting_schema(mut self) -> Self {
        self.schema = SchemaPolicy::Report;
        self
    }

    /// Adds positional arguments.
    pub fn with_arguments(mut self, arguments: Vec<ArgumentSpec>) -> Self {
        self.arguments = arguments;
        self
    }

    /// Adds named options.
    pub fn with_options(mut self, options: Vec<OptionSpec>) -> Self {
        self.options = options;
        self
    }
}

/// Describes a required positional argument.
pub fn required(name: &str, kind: ArgumentType, description: &str) -> ArgumentSpec {
    ArgumentSpec {
        name: name.to_owned(),
        kind,
        description: description.to_owned(),
        required: true,
        variadic: false,
    }
}

/// Describes an optional positional argument.
pub fn optional_argument(name: &str, kind: ArgumentType, description: &str) -> ArgumentSpec {
    ArgumentSpec {
        required: false,
        ..required(name, kind, description)
    }
}

/// Describes an optional argument that may repeat.
pub fn many(name: &str, kind: ArgumentType, description: &str) -> ArgumentSpec {
    ArgumentSpec {
        variadic: true,
        ..optional_argument(name, kind, description)
    }
}

/// Describes an option that takes a value.
pub fn value_option(name: &str, kind: ArgumentType, description: &str) -> OptionSpec {
    OptionSpec {
        name: name.to_owned(),
        kind,
        description: description.to_owned(),
        default_value: String::new(),
        options: Vec::new(),
        flag: false,
    }
}

/// Describes an option whose value is one of a fixed set.
pub fn choice_option(name: &str, description: &str, accepted: &[&str]) -> OptionSpec {
    OptionSpec {
        options: accepted.iter().map(|entry| (*entry).to_owned()).collect(),
        ..value_option(name, ArgumentType::Enum, description)
    }
}

/// Describes an option that takes no value.
pub fn flag_option(name: &str, description: &str) -> OptionSpec {
    OptionSpec {
        flag: true,
        ..value_option(name, ArgumentType::Boolean, description)
    }
}
