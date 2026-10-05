//! The `apply` command: a file of command lines run as one batch under one
//! lock, saved together and filed as one undo entry.

use std::path::Path;

use crate::command::{ArgumentType, CommandSpec, Context, Invocation, dry_run, required, run_line};
use crate::output::{ExitCode, OpResult, Value, failed_at, fields};

/// Splits a line into tokens at spaces and tabs, keeping double-quoted text
/// together.
fn split_line(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    for character in line.chars() {
        if character == '"' {
            quoted = !quoted;
            started = true;
            continue;
        }
        if !quoted && (character == ' ' || character == '\t') {
            if started {
                tokens.push(std::mem::take(&mut current));
                started = false;
            }
            continue;
        }
        current.push(character);
        started = true;
    }
    if started {
        tokens.push(current);
    }
    tokens
}

/// Joins tokens with spaces the way the batch lists them: a space goes before a
/// token only when something was written already.
fn joined(tokens: &[String]) -> String {
    let mut text = String::new();
    for token in tokens {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(token);
    }
    text
}

/// Splits the text of a batch into the token lists of its command lines,
/// skipping blank lines and comments.
fn read_lines(text: &str) -> Vec<Vec<String>> {
    text.split('\n')
        .map(|line| line.trim_matches([' ', '\t', '\r']))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(split_line)
        .collect()
}

/// Runs the command lines of a file against one set of open documents, saving
/// them only when every line succeeded.
pub fn apply_batch(context: &mut Context, call: &Invocation) -> OpResult {
    let argument = call.argument(0);
    let path = context.absolute(Path::new(argument));
    let Ok(bytes) = std::fs::read(&path) else {
        return failed_at(
            ExitCode::Usage,
            "no_such_file",
            format!("Could not read {argument}"),
            argument,
            "",
        );
    };
    let lines = read_lines(&String::from_utf8_lossy(&bytes));
    let mut applied = Value::array();
    let mut out = Value::object();
    out.set("file", argument);
    out.set("commands", Value::count(lines.len()));
    if context.options().dry_run {
        for tokens in &lines {
            applied.push(Value::text(joined(tokens)));
        }
        out.set("would_apply", applied);
        return dry_run(out, "Apply");
    }
    context.set_deferred_saves(true);
    for (index, tokens) in lines.iter().enumerate() {
        let step = run_line(context, tokens);
        if let Some(mut problem) = step.failure {
            context.set_deferred_saves(false);
            problem.message = format!("line {}: {}", index + 1, problem.message);
            return problem.into();
        }
        applied.push(step.value);
    }
    context.set_deferred_saves(false);
    out.set("applied", applied);
    if let Some(problem) = context.collapse_open_history("Apply") {
        return problem.into();
    }
    if let Some(problem) = context.save_open_documents() {
        return problem.into();
    }
    out.set("command", "Apply");
    fields(out)
}

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "apply",
            "",
            "Apply a file of commands under one lock, as one undo entry",
            apply_batch,
        )
        .mutating()
        .with_arguments(vec![required(
            "file",
            ArgumentType::Path,
            "A file of command lines",
        )]),
    ]
}
